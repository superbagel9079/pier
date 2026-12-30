//! The project's files: a tree in the right column (Files), and a file opened over the conversation, to read it
//! coloured by language, edit and save it, see a Markdown file rendered, and see what Pi changed in it (and what you
//! changed and have not saved yet).

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, Color32, RichText, text::LayoutJob};
use pier::session::transcript::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Larger files are not opened in Pier (the system's app is offered).
const SIZE_MAX: u64 = 4 * 1024 * 1024;
/// Folders listed only with the hidden files: their contents are tools' and machines', not the project's.
const SKIPPED: [&str; 4] = [".git", "node_modules", "target", "__pycache__"];
/// The tree reads its folders again this often (seconds), to show what Pi or another program made or deleted.
const RELIST: f64 = 2.0;
/// A search walks the project again this often (seconds) while its words stay the same.
const REFIND: f64 = 5.0;
/// A search lists at most this many files, walking at most this many.
const FOUND_MAX: usize = 200;
const WALK_MAX: usize = 300_000;

/// How an open file is shown.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// Rendered (Markdown).
    Preview,
    /// The text, coloured and editable.
    Source,
    /// What Pi changed in it, and your unsaved edits.
    Changes,
}

fn request_id() -> egui::Id {
    egui::Id::NULL.with("file_open_request")
}

/// A file to open: in `mode`, else its usual one; at `line`, in its source.
#[derive(Clone, Default)]
pub struct Request {
    pub path: PathBuf,
    pub mode: Option<Mode>,
    pub line: Option<usize>,
}

/// Asks the window to open `path` (in `mode`, else the file's usual one).
pub fn request(ctx: &egui::Context, path: PathBuf, mode: Option<Mode>) {
    ctx.data_mut(|d| d.insert_temp(request_id(), Request { path, mode, line: None }));
}

/// Asks the window to open `path`, at `line` when there is one.
pub fn request_line(ctx: &egui::Context, path: PathBuf, line: Option<usize>) {
    ctx.data_mut(|d| d.insert_temp(request_id(), Request { path, mode: None, line }));
}

/// The file asked for this frame, if any.
pub fn take_request(ctx: &egui::Context) -> Option<Request> {
    ctx.data_mut(|d| d.remove_temp(request_id()))
}

/// `path` with its `.` and `..` resolved by name alone (no disk access).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether `path` lies in `folder`, by name: `..` and absolute paths that leave it do not.
pub fn inside_by_name(folder: &Path, path: &Path) -> bool {
    let low = |p: &Path| lexical(p).to_string_lossy().replace('\\', "/").to_lowercase();
    let (f, p) = (low(folder), low(&folder.join(path)));
    let f = f.trim_end_matches('/');
    p.strip_prefix(f).is_some_and(|rest| rest.starts_with('/'))
}

/// Whether `path` lies in `folder`, links followed where they exist: Pier opens and saves only the project's files.
pub fn inside(folder: &Path, path: &Path) -> bool {
    let Ok(root) = std::fs::canonicalize(folder) else { return false };
    // By name before the disk (a network path would call its host): the folder's own, or the one it leads to, which git
    // says (a folder opened through a junction or its short name).
    let real = root.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    if !inside_by_name(folder, path) && !inside_by_name(Path::new(&real), path) {
        return false;
    }
    // Not on disk yet (deleted, not made): its nearest folder that is decides, links followed (a junction in the
    // project pointing out of it is caught).
    let full = folder.join(path);
    full.ancestors().find_map(|a| std::fs::canonicalize(a).ok()).is_some_and(|p| p.starts_with(&root))
}

/// Whether a file of `folder` is edited here and not saved.
pub(super) fn unsaved_in(files: &[FilePage], folder: &Path) -> bool {
    files.iter().any(|f| f.dirty() && inside_by_name(folder, &f.path))
}

pub fn is_markdown(path: &Path) -> bool {
    matches!(extension(path).as_str(), "md" | "markdown" | "mdx")
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The language egui colours a file as, by its extension (C-like languages as C++, PowerShell as shell).
pub fn language(path: &Path) -> Option<&'static str> {
    Some(match extension(path).as_str() {
        "rs" => "rs",
        "py" | "pyw" => "py",
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => "js",
        "json" | "jsonc" | "json5" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sql" => "sql",
        "sh" | "bash" | "zsh" | "ps1" | "psm1" | "bat" | "cmd" => "sh",
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "cs" | "java" | "go" | "kt" | "swift" | "dart" | "php" => "cpp",
        _ => return None,
    })
}

/// A file's icon, by kind: text, code, or any other.
pub fn file_icon(path: &Path) -> icons::Icon {
    match extension(path).as_str() {
        _ if is_markdown(path) => icons::FILE_TEXT,
        "txt" | "log" | "csv" | "rst" | "adoc" | "pdf" | "doc" | "docx" | "xlsx" | "pptx" => icons::FILE_TEXT,
        _ if language(path).is_some() => icons::FILE_CODE,
        "html" | "htm" | "xml" | "svg" | "css" | "scss" | "less" | "ini" | "cfg" | "lua" | "rb" | "zig" => icons::FILE_CODE,
        _ => icons::FILE,
    }
}

/// The colour a file's name is marked with in the tree, by kind.
pub fn kind_color(path: &Path, t: &style::Theme) -> Color32 {
    match extension(path).as_str() {
        // From the theme's own colours, so they read on its background, dark or light, and sit with its accent.
        "rs" => style::mix(t.red, t.yellow, 0.45),
        "py" | "pyw" => t.link,
        "js" | "jsx" | "mjs" | "cjs" => t.yellow,
        "ts" | "tsx" | "mts" | "cts" => style::mix(t.link, t.accent, 0.5),
        "md" | "markdown" | "mdx" => style::mix(t.link, t.fg, 0.25),
        "json" | "toml" | "yaml" | "yml" | "ini" | "cfg" => t.green,
        "html" | "htm" | "xml" | "svg" | "pdf" => t.red,
        "docx" => t.link,
        "xlsx" | "csv" => t.green,
        "pptx" => style::mix(t.red, t.yellow, 0.5),
        "css" | "scss" | "less" => style::mix(t.accent, t.red, 0.4),
        "sh" | "bash" | "ps1" | "bat" | "cmd" => style::mix(t.green, t.link, 0.5),
        "c" | "h" | "cpp" | "cc" | "hpp" | "cs" | "java" | "go" => style::mix(t.link, t.dim, 0.4),
        _ => t.dim,
    }
}

/// A Markdown source coloured by line: headings, lists, quotes, fenced code, and `code` and links inside a line.
fn markdown_job(text: &str, font: egui::FontId, t: &style::Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    let plain = |c: Color32| egui::TextFormat::simple(font.clone(), c);
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            job.append(line, 0.0, plain(t.dim));
            continue;
        }
        if fenced {
            job.append(line, 0.0, plain(style::mix(t.fg, t.green, 0.45)));
            continue;
        }
        if trimmed.starts_with('#') {
            job.append(line, 0.0, egui::TextFormat { color: t.accent, ..plain(t.accent) });
            continue;
        }
        if trimmed.starts_with('>') {
            job.append(line, 0.0, egui::TextFormat { italics: true, ..plain(t.dim) });
            continue;
        }
        // Inline: `code` and [links](…) coloured, list markers dimmed.
        let marker = ["- ", "* ", "+ "].iter().any(|m| trimmed.starts_with(m))
            || trimmed.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let mut rest = line;
        if marker {
            let cut = line.len() - trimmed.len() + trimmed.find(' ').map_or(0, |k| k + 1);
            job.append(&line[..cut], 0.0, plain(t.yellow));
            rest = &line[cut..];
        }
        let mut code = false;
        for (k, piece) in rest.split('`').enumerate() {
            if k > 0 {
                job.append("`", 0.0, plain(t.dim));
            }
            if code {
                job.append(piece, 0.0, plain(t.link));
            } else {
                job.append(piece, 0.0, plain(t.fg));
            }
            code = !code;
        }
    }
    job
}

/// A text laid out, and what it was laid out for: a hash of its words, width and colours, and a galley the fonts keep for
/// as long as their glyphs stay where they are (another one: all is laid out again).
struct Laid {
    key: u64,
    fonts: std::sync::Arc<egui::Galley>,
    galley: std::sync::Arc<egui::Galley>,
}

/// Longer, a line is wrapped whatever the setting says: laid out whole, it would cost each frame as much as a file.
const LINE_MAX: usize = 10_000;

/// An open file: its text as on disk and as being edited, and how it is shown.
pub struct FilePage {
    pub path: PathBuf,
    /// The project folder it is shown under (for its relative name).
    pub folder: PathBuf,
    mode: Mode,
    /// The text as last read or saved, and as edited: both with `\n` line ends (see `crlf`).
    disk: String,
    buffer: String,
    /// The file's lines end with `\r\n`: kept so on save, so editing does not change every line of a Windows file.
    crlf: bool,
    /// Counts the buffer's changes: what is worked out from it (your edits' diff) is kept until it moves.
    generation: u64,
    own_diff: Option<(u64, String)>,
    /// The source as last coloured and laid out, for what `Laid` says.
    laid: Option<Laid>,
    /// The frame it was last drawn at.
    laid_at: u64,
    /// The line it was opened at, lit until the text changes, and whether it is still to be scrolled to.
    line: Option<usize>,
    go: bool,
    /// What Ctrl+F found, and for which text (`generation`) and words.
    found: (u64, String, Vec<Range<usize>>),
    /// The Markdown preview's blocks and their heights, so a long file draws only what is in view.
    doc: super::markdown::Doc,
    /// Why the file is not shown as text (too big, not text, unreadable).
    problem: Option<String>,
    /// A picture (PNG, JPEG, BMP, SVG): its bytes, shown as it is rather than as text.
    picture: Option<(String, std::sync::Arc<[u8]>)>,
    /// A Word, Excel or PowerPoint file, a PDF: shown as what it is.
    document: Option<super::document_view::Document>,
    save_error: Option<String>,
    /// The file changed on disk since it was read (someone else's edit): only "Keep mine" writes over it.
    changed_outside: bool,
    /// When it was last saved (egui time), for a moment of "Saved".
    saved_at: Option<f64>,
    /// When the file was last written, as last read or saved here, and when that was last looked at (egui time).
    modified: Option<std::time::SystemTime>,
    looked_at: f64,
}

impl FilePage {
    /// Once a frame: a source no longer drawn lets its layout go (tens of megabytes for a long file).
    pub fn forget_layout(&mut self, frame: u64) {
        if self.laid_at + 1 < frame {
            self.laid = None;
        }
    }

    pub fn open(path: PathBuf, folder: PathBuf, mode: Option<Mode>) -> Self {
        let mut page = Self {
            mode: mode.unwrap_or(if is_markdown(&path) { Mode::Preview } else { Mode::Source }),
            path,
            folder,
            disk: String::new(),
            buffer: String::new(),
            crlf: false,
            generation: 0,
            own_diff: None,
            laid: None,
            laid_at: 0,
            line: None,
            go: false,
            found: Default::default(),
            doc: Default::default(),
            problem: None,
            picture: None,
            document: None,
            save_error: None,
            changed_outside: false,
            saved_at: None,
            modified: None,
            looked_at: 0.0,
        };
        page.read();
        page
    }

    /// Asks for another mode of the same file (from the Changes list or the tree).
    pub fn set_mode(&mut self, mode: Option<Mode>) {
        if let Some(m) = mode {
            self.mode = m;
        }
    }

    /// Shows its source with `line` (from 1) in sight and lit.
    pub fn go_to_line(&mut self, line: usize) {
        self.mode = Mode::Source;
        self.line = Some(line);
        self.go = true;
    }

    /// Looks for `words` in the text, again only when one of them changed; how many times they are there.
    fn find(&mut self, words: &str) -> usize {
        if self.found.0 != self.generation || self.found.1 != words {
            self.found = (self.generation, words.to_owned(), super::search::hits_in_lines(&self.buffer, words));
        }
        self.found.2.len()
    }

    /// The file's text from disk, with `\n` line ends; why not, when it cannot be shown as text.
    fn load(path: &Path) -> Result<(String, bool), String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("Cannot read it: {e}"))?;
        if meta.len() > SIZE_MAX {
            return Err(format!("Too big to open here ({} MB).", meta.len() / (1024 * 1024)));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Cannot read it: {e}"))?;
        if bytes.contains(&0) {
            return Err("Not a text file.".into());
        }
        let text = String::from_utf8(bytes).map_err(|_| "Not UTF-8 text.".to_owned())?;
        // Every line, or none is touched: a file of mixed ends keeps each line as it is.
        let crlf = text.contains('\n') && text.matches('\n').count() == text.matches("\r\n").count();
        Ok(if crlf { (text.replace("\r\n", "\n"), true) } else { (text, false) })
    }

    fn read(&mut self) {
        self.read_again(false);
    }

    /// `unasked`: a document keeps what is typed in it while it is read.
    fn read_again(&mut self, unasked: bool) {
        self.modified = Self::modified(&self.path);
        self.problem = None;
        self.changed_outside = false;
        self.generation += 1;
        // Still to be shown: the line was asked for in the file as it is now.
        self.line = self.line.filter(|_| self.go);
        if pier::document::kind(&self.path).is_some() {
            match &mut self.document {
                Some(document) => document.read(unasked),
                None => self.document = Some(super::document_view::Document::open(&self.path)),
            }
            return;
        }
        if is_picture(&self.path) {
            // A new address each read, whichever page reads it, so egui decodes the file again rather than showing the
            // old picture.
            static READS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.picture = match std::fs::read(&self.path) {
                Ok(bytes) if bytes.len() as u64 <= SIZE_MAX * 8 => {
                    let ext = self.path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    Some((format!("bytes://pier-file/{n}/{}.{ext}", self.path.display()), pier::attach::drawable(bytes).into()))
                }
                Ok(_) => {
                    self.problem = Some("Too big to show here.".into());
                    None
                }
                Err(e) => {
                    self.problem = Some(format!("Cannot read it: {e}"));
                    self.modified = None; // held by another program for now: tried again
                    None
                }
            };
            return;
        }
        match Self::load(&self.path) {
            Ok((text, crlf)) => {
                self.disk = text.clone();
                self.buffer = text;
                self.crlf = crlf;
            }
            Err(why) => {
                if why.starts_with("Cannot read it") {
                    self.modified = None; // held by another program for now: tried again
                }
                self.problem = Some(why);
            }
        }
    }

    fn modified(path: &Path) -> Option<std::time::SystemTime> {
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    /// Once a second while it shows: written by someone else since (Pi, another program), it is read again, or said to
    /// have changed when you have edits here.
    fn follow_disk(&mut self, now: f64) {
        if self.document.as_mut().is_some_and(super::document_view::Document::outrun) {
            self.changed_outside = true;
        }
        if now - self.looked_at < 1.0 {
            return;
        }
        self.looked_at = now;
        let modified = Self::modified(&self.path);
        // Held by another program when it was read: tried again.
        let again = self.document.as_ref().is_some_and(super::document_view::Document::failed);
        if modified.is_none() || (modified == self.modified && !again) {
            return;
        }
        if self.dirty() {
            self.modified = modified;
            self.changed_outside = match &self.document {
                Some(document) => pier::document::bytes(&self.path).is_ok_and(|bytes| !document.is_on_disk(&bytes)),
                None => Self::load(&self.path).is_ok_and(|(text, _)| text != self.disk),
            };
        } else {
            self.read_again(true);
        }
    }

    /// The editor changed the buffer.
    fn edited(&mut self) {
        self.generation += 1;
        self.line = None;
    }

    /// Your edits as a unified diff, worked out again only when the buffer changed.
    fn own_diff(&mut self) -> &str {
        if self.own_diff.as_ref().is_none_or(|(g, _)| *g != self.generation) {
            let diff = pier::session::diff::unified(&self.disk, &self.buffer);
            self.own_diff = Some((self.generation, diff));
        }
        self.own_diff.as_ref().map_or("", |(_, d)| d)
    }
    /// The file's name, for its tab.
    pub fn name(&self) -> String {
        pier::text::file_name(&self.path)
    }

    /// Ctrl+S or the button: a page in a window of its own is asked for its last letters, and saves then.
    fn ask_save(&mut self, now: f64) {
        if self.document.as_ref().is_none_or(|d| d.save_now()) {
            self.save(now, false);
        }
    }

    /// Saves (closing its tab): true once it is on disk.
    pub fn save_now(&mut self, now: f64) -> bool {
        self.save(now, false);
        !self.dirty()
    }

    pub fn dirty(&self) -> bool {
        self.problem.is_none() && self.buffer != self.disk || self.document.as_ref().is_some_and(|d| d.dirty())
    }

    /// Whether Ctrl+W is pressed in it; `focus`: what has the keyboard.
    pub fn is_typed_in(&mut self, focus: Option<egui::Id>) -> bool {
        self.paper().is_some_and(|p| std::mem::take(&mut p.close)) || self.has_focus(focus)
    }

    /// Its text has the keyboard, or its cells, or the line above them.
    fn has_focus(&self, focus: Option<egui::Id>) -> bool {
        focus.is_some_and(|f| ["file_editor", "file_bar"].iter().any(|name| f == egui::Id::NULL.with((name, &self.path))))
    }

    /// The window its document shows in, when it has one.
    pub fn paper(&mut self) -> Option<&mut super::paper::Paper> {
        self.document.as_mut()?.paper()
    }

    /// Writes the buffer. Unless `force`, first checks that the file on disk is still what was read: if someone else
    /// (Pi) changed it, nothing is written and the page says so. The check compares the text, not the time, so an
    /// edit landing in the same second is still seen.
    fn save(&mut self, now: f64, force: bool) {
        if !force {
            let same = match &self.document {
                Some(document) => pier::document::bytes(&self.path).map(|bytes| document.is_on_disk(&bytes)),
                None => Self::load(&self.path).map(|(text, _)| text == self.disk),
            };
            match same {
                Ok(true) => {}
                // Deleted meanwhile: saving makes it again, as an editor does.
                Err(_) if !self.path.exists() => {}
                _ => {
                    self.changed_outside = true;
                    return;
                }
            }
        }
        // A link is followed: its target is written, the link stays a link.
        let target = match std::fs::symlink_metadata(&self.path) {
            Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone()),
            _ => self.path.clone(),
        };
        let bytes = match &self.document {
            Some(document) => document.save(),
            None if self.crlf => Ok(self.buffer.replace('\n', "\r\n").into_bytes()),
            None => Ok(self.buffer.clone().into_bytes()),
        };
        let written = bytes.and_then(|bytes| match pier::files::write_atomic(&target, &bytes) {
            Ok(()) => Ok(bytes),
            Err(e) if self.document.is_some() => Err(format!("{e}. If it is open in another program, close it there.")),
            Err(e) => Err(e.to_string()),
        });
        match written {
            Ok(bytes) => {
                match &mut self.document {
                    Some(document) => document.saved(bytes),
                    None => self.disk = self.buffer.clone(),
                }
                self.generation += 1;
                self.changed_outside = false;
                self.save_error = None;
                self.saved_at = Some(now);
                self.modified = Self::modified(&target);
            }
            Err(e) => self.save_error = Some(format!("Not saved: {e}")),
        }
    }
    fn relative(&self) -> String {
        let rel = self.path.strip_prefix(&self.folder).unwrap_or(&self.path);
        rel.to_string_lossy().replace('\\', "/")
    }
}

/// `path`'s text; why not, when it cannot be shown as text.
pub fn text_of(path: &Path) -> Result<String, String> {
    FilePage::load(path).map(|(text, _)| text)
}

/// The pictures no open file shows any more (its tab closed, the file read again) are let go: each keeps its pixels in
/// memory otherwise.
pub fn drop_pictures(ctx: &egui::Context, files: &[FilePage]) {
    let id = egui::Id::NULL.with("file pictures");
    let now: Vec<String> = files.iter().filter_map(|f| f.picture.as_ref().map(|(uri, _)| uri.clone())).collect();
    let before: Vec<String> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    if before != now {
        before.iter().filter(|uri| !now.contains(uri)).for_each(|uri| ctx.forget_image(uri));
        ctx.data_mut(|d| d.insert_temp(id, now));
    }
}

/// The same file, however the path is written (Windows: case, slashes).
pub fn same_file(a: &Path, b: &Path) -> bool {
    let key = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    key(a) == key(b)
}

/// The open file, in place of the conversation; returns true on Escape (back to the conversation). `named`: its name
/// in its head (a pane's head says it already).
pub fn show(page: &mut FilePage, ui: &mut egui::Ui, pi_diffs: &[&str], named: bool) -> bool {
    let t = style::theme(ui);
    let now = ui.input(|i| i.time);
    let mut close = false;
    page.follow_disk(now);
    let search = super::panes::file_id(&page.path);
    // Side by side, the key is for the file being typed in; typing nowhere, for one with edits.
    let focus = ui.memory(|m| m.focused());
    let mine = page.has_focus(focus) || (focus.is_none() && page.dirty());
    let save_key = (named || mine) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
    if save_key && page.dirty() {
        page.ask_save(now);
    }
    egui::CentralPanel::default().frame(style::clear(egui::Margin { left: 24, right: 24, top: 10, bottom: 12 })).show(ui, |ui| {
        // The modes, Settings' segmented choice: Preview for Markdown only; Changes counts Pi's edits. On a line of their
        // own when the head is too narrow for them.
        let edits = if pi_diffs.is_empty() { "Changes".to_owned() } else { format!("Changes {}", pi_diffs.len()) };
        let mut modes = vec![(Mode::Source, "Source"), (Mode::Changes, edits.as_str())];
        if is_markdown(&page.path) {
            modes.insert(0, (Mode::Preview, "Preview"));
        }
        let mut modes_fit = true;
        let rel = page.relative();
        // The head: the file's name and folder, the modes, Save, the system's app, close.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Nothing here comes and goes with an edit: the tab shows the dot, Save is always in its place.
            // Right to left: the file's actions (the system's app, read again, Save), a hairline, then the modes. All
            // of one height (26) and one text size, so the row reads as one bar.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if let Some(document) = &mut page.document {
                    document.receive(ui);
                }
                if style::icon_button(ui, icons::FOLDER_OPEN, "Open with the system's app", false).clicked() {
                    let _ = super::open_in_editor(&page.path);
                }
                let again = if page.document.as_ref().is_some_and(|d| !d.is_editable()) {
                    "Read it again from disk"
                } else {
                    "Read it again from disk (your unsaved edits are lost)"
                };
                if style::icon_button(ui, icons::REFRESH, again, false).clicked() {
                    page.read();
                }
                if page.document.as_ref().is_some_and(|d| d.is_editable()) {
                    save_button(ui, page, now);
                    ui.add_space(4.0);
                }
                if let Some(document) = &mut page.document {
                    document.tools(ui, search);
                    if named {
                        ui.add_space(8.0);
                        name(ui, &rel, &page.path, &t);
                    }
                    return;
                }
                if page.mode == Mode::Source {
                    use std::sync::atomic::Ordering;
                    let wrap = pier::settings::WRAP_FILES.load(Ordering::Relaxed);
                    let hint =
                        if wrap { "Wrap lines: on (long lines go on at the edge)" } else { "Wrap lines: off (long lines scroll sideways)" };
                    if style::icon_button(ui, icons::WRAP_TEXT, hint, wrap).clicked() {
                        pier::settings::WRAP_FILES.store(!wrap, Ordering::Relaxed);
                    }
                }
                ui.add_space(4.0);
                save_button(ui, page, now);
                modes_fit = style::segmented_width(ui, &modes) + 24.0 <= ui.available_width();
                if modes_fit {
                    ui.add_space(8.0);
                    let (bar, _) = ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
                    ui.painter().vline(bar.center().x, bar.y_range(), egui::Stroke::new(1.0, t.line));
                    ui.add_space(8.0);
                    style::segmented(ui, &mut page.mode, &modes);
                }
                // Last, in the room left; without enough of it, its tab says the name.
                if named && ui.available_width() > 90.0 {
                    name(ui, &rel, &page.path, &t);
                }
            });
        });
        if !modes_fit && page.document.is_none() {
            style::segmented(ui, &mut page.mode, &modes);
        }
        if page.changed_outside {
            ui.add_space(4.0);
            let (mine, theirs) = style::notice(ui, t.yellow, "Pi or another program changed this file.", |ui| {
                // Right to left: the safe choice nearest the words.
                let mine = ui.add(style::button(ui, "Keep mine")).tip("Saves your version over theirs").clicked();
                let theirs = ui.add(style::button(ui, "Load theirs")).tip("Your edits are lost").clicked();
                (mine, theirs)
            });
            if mine {
                page.save(now, true);
            } else if theirs {
                page.read();
            }
        }
        if let Some(e) = page.save_error.clone() {
            ui.add_space(4.0);
            style::notice(ui, t.red, &e, |_| ());
        }
        ui.add_space(6.0);
        if let Some(document) = &mut page.document {
            let asked = document.show(ui, search);
            if asked.save && page.dirty() {
                page.save(now, false);
            }
            close |= asked.escape;
            return;
        }
        if let Some((uri, bytes)) = &page.picture {
            // As big as it is, smaller when it does not fit; centred.
            ui.add_space(12.0);
            let room = ui.available_size() - egui::vec2(24.0, 24.0);
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Image::from_bytes(uri.clone(), egui::load::Bytes::Shared(bytes.clone())).max_size(room).fit_to_original_size(1.0),
                );
            });
            return;
        }
        if let Some(problem) = &page.problem {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(problem).color(t.dim));
                if ui.add(style::button(ui, "Open with the system's app")).clicked() {
                    let _ = super::open_in_editor(&page.path);
                }
            });
            return;
        }
        // The search is in the text itself.
        if super::search::opened(ui.ctx(), search) {
            page.mode = Mode::Source;
        }
        // The scroll bars go along the card's edges: its margin is inside what scrolls.
        let card = egui::Frame::new().fill(t.wash(0.03)).corner_radius(style::radius(ui).min(8));
        let body = card.inner_margin(egui::Margin::symmetric(14, 10));
        match page.mode {
            Mode::Preview => {
                card.show(ui, |ui| {
                    super::style::scrolled(
                        ui,
                        egui::ScrollArea::vertical().id_salt(("file_preview", &page.path)).auto_shrink(false),
                        [false, true],
                        |ui| {
                            egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 20)).show(ui, |ui| {
                                // In the middle of a wide window, as the conversation.
                                let room = ui.available_width();
                                let width = room.min(super::transcript_view::COLUMN);
                                ui.horizontal_top(|ui| {
                                    ui.add_space(((room - width) / 2.0).round());
                                    ui.vertical(|ui| {
                                        ui.set_width(width);
                                        super::markdown::show_doc(ui, &mut page.doc, &page.buffer, page.generation);
                                    });
                                });
                            });
                        },
                    );
                });
            }
            Mode::Source => source(ui, page, card, search),
            Mode::Changes => changes(ui, page, pi_diffs, body),
        }
    });
    // Not the Escape that leaves the editor, nor one that closes a menu.
    if style::escape(ui.ctx()) {
        // The search first, wherever it was left.
        let mut find = super::search::get(ui.ctx(), search);
        if find.open && (page.mode == Mode::Source || page.document.is_some()) {
            find.open = false;
            super::search::set(ui.ctx(), search, find);
        } else {
            close = true;
        }
    }
    super::search::drawn(ui.ctx());
    close
}

/// Always in its place and of one width: only its fill and words change.
fn save_button(ui: &mut egui::Ui, page: &mut FilePage, now: f64) {
    let t = style::theme(ui);
    let dirty = page.dirty();
    let just_saved = page.saved_at.is_some_and(|at| now - at < 1.5);
    if just_saved {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
    let save = if dirty {
        style::primary(ui, "Save")
    } else {
        let label = if just_saved { RichText::new("Saved").color(t.green) } else { RichText::new("Save").color(t.dim) };
        egui::Button::new(label).frame_when_inactive(false)
    };
    let save = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(12.0, 4.0);
            ui.add_enabled(dirty, save.min_size(egui::vec2(64.0, 26.0)))
        })
        .inner
        .tip("Ctrl+S");
    if save.clicked() {
        page.ask_save(now);
    }
}

/// The file's name, then its folder, in the room left of its head.
fn name(ui: &mut egui::Ui, rel: &str, path: &Path, t: &style::Theme) {
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add(style::image(file_icon(path), 16.0).tint(kind_color(path, t)));
        let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let font = egui::FontId::new(egui::TextStyle::Body.resolve(ui.style()).size, style::bold());
        style::file_label(ui, name, font, ui.visuals().text_color());
        if !dir.is_empty() && ui.available_width() > 50.0 {
            ui.add(egui::Label::new(RichText::new(dir).small().color(t.dim)).truncate());
        }
    });
}

/// The text with line numbers, coloured by language, edited in place. `search`: whose Ctrl+F it is.
fn source(ui: &mut egui::Ui, page: &mut FilePage, body: egui::Frame, search: u64) {
    let t = style::theme(ui);
    let room = ui.available_rect_before_wrap();
    let find = super::search::bar(ui, search, "Find in the file", false, room, |words| page.find(words));
    let found = if find.open { std::mem::take(&mut page.found.2) } else { Vec::new() };
    let current = found.get(find.current.min(found.len().saturating_sub(1)));
    // The letter to bring in sight, once: the match gone to, or the start of the line the file was opened at.
    let mut go = current.filter(|_| find.jump).map(|hit| hit.start);
    if std::mem::take(&mut page.go) {
        page.line = page.line.map(|n| n.clamp(1, page.buffer.split('\n').count()));
        go = page.line.map(|n| page.buffer.split_inclusive('\n').take(n - 1).map(|line| line.chars().count()).sum());
    }
    if find.jump {
        super::search::jumped(ui.ctx(), search);
    }
    let lang = language(&page.path);
    let markdown = is_markdown(&page.path);
    let wrap =
        pier::settings::WRAP_FILES.load(std::sync::atomic::Ordering::Relaxed) || page.buffer.split('\n').any(|line| line.len() > LINE_MAX);
    let scroll = if wrap { egui::ScrollArea::vertical() } else { egui::ScrollArea::both() };
    body.show(ui, |ui| {
        super::style::scrolled(ui, scroll.id_salt(("file_source", &page.path)).auto_shrink(false), [!wrap, true], |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 14, top: 10, bottom: 10 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let mono = egui::TextStyle::Monospace.resolve(ui.style());
                // The gutter, as wide as the last line's number; the numbers are painted once the text is laid out,
                // each level with its own line.
                let lines = page.buffer.lines().count().max(1) + usize::from(page.buffer.ends_with('\n'));
                let digit = ui.fonts_mut(|f| f.glyph_width(&mono, '0'));
                let gutter_w = digit * lines.to_string().len().max(2) as f32;
                let mut laid = page.laid.take();
                let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
                    let width = if wrap { width } else { f32::INFINITY };
                    let fonts = ui.painter().layout_no_wrap("Pier".to_owned(), mono.clone(), t.fg);
                    let key = egui::util::hash((
                        text.as_str(),
                        width.to_bits(),
                        &mono,
                        [t.bg, t.card, t.fg, t.dim, t.accent, t.yellow, t.green, t.link],
                    ));
                    if let Some(l) = laid.as_ref()
                        && l.key == key
                        && std::sync::Arc::ptr_eq(&l.fonts, &fonts)
                    {
                        return l.galley.clone();
                    }
                    let mut job = if markdown {
                        markdown_job(text.as_str(), mono.clone(), &t)
                    } else if let Some(lang) = lang {
                        style::code(ui, text.as_str(), lang)
                    } else {
                        LayoutJob::simple(text.as_str().to_owned(), mono.clone(), t.fg, f32::INFINITY)
                    };
                    job.wrap.max_width = width;
                    let galley = ui.painter().layout_job(job);
                    laid = Some(Laid { key, fonts, galley: galley.clone() });
                    galley
                };
                ui.horizontal_top(|ui| {
                    let (gutter, _) = ui.allocate_exact_size(egui::vec2(gutter_w, 0.0), egui::Sense::hover());
                    // Under the letters: their place is known only once the text is laid out.
                    let under = ui.painter().add(egui::Shape::Noop);
                    let out = egui::TextEdit::multiline(&mut page.buffer)
                        .id(egui::Id::NULL.with(("file_editor", &page.path)))
                        .code_editor()
                        // In the text's own font, so it sits on line 1 as typed text will.
                        .hint_text(RichText::new("Empty file").font(mono.clone()).color(t.dim.gamma_multiply(0.7)))
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .desired_width(f32::INFINITY)
                        .lock_focus(true)
                        .layouter(&mut layouter)
                        .show(ui);
                    if out.response.changed() {
                        page.edited();
                    }
                    if let Some(at) = go {
                        let place = out.galley.pos_from_cursor(egui::text::CCursor::new(at)).translate(out.galley_pos.to_vec2());
                        // With room around it: it comes to the middle, and does not move when it is near it already.
                        let around = egui::vec2(40.0, (room.height() / 2.0 - place.height()).max(0.0));
                        ui.scroll_to_rect(place.expand2(around), None);
                    }
                    // Numbered in order, painted only where they show: a long file has thousands of lines.
                    let color = t.dim.gamma_multiply(0.7);
                    let seen = ui.clip_rect().y_range();
                    let mut line = 1;
                    let mut start = true;
                    let mut marks = Vec::new();
                    let mut letters = 0..0;
                    for row in &out.galley.rows {
                        letters = letters.end..letters.end + row.char_count_including_newline().0;
                        if start {
                            let y = out.galley_pos.y + row.rect().center().y;
                            if y > seen.max + 40.0 {
                                break;
                            }
                            if y >= seen.min - 40.0 {
                                let at = egui::pos2(gutter.right(), y);
                                ui.painter().text(at, egui::Align2::RIGHT_CENTER, line.to_string(), mono.clone(), color);
                            }
                            line += 1;
                        }
                        start = row.ends_with_newline;
                        let band = row.rect().translate(out.galley_pos.to_vec2());
                        if band.bottom() < seen.min || band.top() > seen.max {
                            continue;
                        }
                        // `line` is the next one's number by now.
                        if page.line == Some(line - 1) {
                            let whole = egui::Rect::from_x_y_ranges(room.x_range(), band.y_range());
                            marks.push(egui::Shape::rect_filled(whole, 0, t.tint(t.accent, 0.14)));
                        }
                        let first = found.partition_point(|hit| hit.end <= letters.start);
                        for hit in found[first..].iter().take_while(|hit| hit.start < letters.end) {
                            let x = |at: usize| band.left() + row.x_offset(at.saturating_sub(letters.start).into());
                            let words = egui::Rect::from_x_y_ranges(x(hit.start)..=x(hit.end), band.y_range());
                            marks.push(egui::Shape::rect_filled(words, 2, t.yellow.gamma_multiply(0.35)));
                            if Some(hit) == current {
                                let edge = egui::Stroke::new(1.0, t.yellow);
                                marks.push(egui::Shape::rect_stroke(words, 2, edge, egui::StrokeKind::Outside));
                            }
                        }
                    }
                    ui.painter().set(under, egui::Shape::Vec(marks));
                });
                page.laid = laid;
                page.laid_at = ui.ctx().cumulative_frame_nr();
            });
        });
    });
    if find.open {
        page.found.2 = found;
    }
}

/// Pi's changes to the file in this conversation, then yours not saved yet.
fn changes(ui: &mut egui::Ui, page: &mut FilePage, pi_diffs: &[&str], body: egui::Frame) {
    let t = style::theme(ui);
    super::style::scrolled(
        ui,
        egui::ScrollArea::vertical().id_salt(("file_changes", &page.path)).auto_shrink(false),
        [false, true],
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if page.dirty() {
                ui.label(style::strong("Your edits, not saved yet"));
                let path = page.path.clone();
                let diff = page.own_diff();
                if diff.is_empty() {
                    // Lines compare equal: only a line end at the very end differs.
                    ui.label(RichText::new("Only the file's last line end changed.").color(t.dim));
                } else {
                    body.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        super::diff_view::show(ui, ("file_own_diff", &path), diff, 400.0);
                    });
                }
            }
            if pi_diffs.is_empty() {
                if !page.dirty() {
                    ui.label(RichText::new("Neither Pi nor you changed this file in this conversation.").color(t.dim));
                }
                return;
            }
            for (n, diff) in pi_diffs.iter().enumerate() {
                let title = if pi_diffs.len() > 1 { format!("Pi's edit {} of {}", n + 1, pi_diffs.len()) } else { "Pi's edit".to_owned() };
                ui.label(style::strong(title));
                body.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::diff_view::show(ui, ("file_pi_diff", &page.path, n), diff, 500.0);
                });
            }
        },
    );
}

/// Pi's diffs of `path` in the conversation's entries.
pub fn pi_diffs<'a>(entries: &'a [Entry], folder: &Path, path: &Path) -> Vec<&'a str> {
    let key = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    let want = key(path);
    super::info::touched(folder, entries).into_iter().filter(|f| key(&folder.join(&f.path)) == want).flat_map(|f| f.diffs).collect()
}

/// The tree's state for one folder: which folders are unfolded, what each listed (and when), the filter and what it
/// found (and when): read again now and then, never every frame.
#[derive(Clone, Default)]
struct Tree {
    open: HashSet<PathBuf>,
    listed: HashMap<PathBuf, Vec<(String, bool)>>,
    listed_at: f64,
    filter: String,
    /// The words last searched for.
    searched: String,
}

/// Whether to list hidden files and folders (a dot name, Windows' hidden mark, the tools' folders), for every project.
fn hidden_id() -> egui::Id {
    egui::Id::NULL.with("files_show_hidden")
}

/// Hidden: a name starting with a dot, Windows' hidden or system mark, or a tool's folder.
fn is_hidden(entry: &std::fs::DirEntry, name: &str, is_dir: bool) -> bool {
    if name.starts_with('.') || (is_dir && SKIPPED.contains(&name)) {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
        if entry.metadata().is_ok_and(|m| m.file_attributes() & 0x6 != 0) {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = entry;
    false
}

fn list(dir: &Path, hidden: bool) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let is_dir = e.file_type().ok()?.is_dir();
                    (hidden || !is_hidden(&e, &name, is_dir)).then_some((name, is_dir))
                })
                .collect()
        })
        .unwrap_or_default();
    // Folders first, then by name as people read it.
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    out
}

/// The search under way: a walk for words changed since stops.
static SEARCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The files whose name holds `filter`, under `root` (a few hundred at most), the nearest folders first: past `most`
/// names looked at, what is left out is the deepest. `going`: false to stop.
fn find(root: &Path, filter: &str, hidden: bool, most: usize, going: impl Fn() -> bool) -> Vec<PathBuf> {
    let filter = filter.to_lowercase();
    let mut found = Vec::new();
    let mut folders = std::collections::VecDeque::from([root.to_path_buf()]);
    let mut walked = 0;
    while let Some(dir) = folders.pop_front().filter(|_| going()) {
        for (name, is_dir) in list(&dir, hidden) {
            walked += 1;
            let path = dir.join(&name);
            if is_dir {
                folders.push_back(path);
            } else if name.to_lowercase().contains(&filter) {
                found.push(path);
                if found.len() >= FOUND_MAX {
                    return found;
                }
            }
            if walked > most {
                return found;
            }
        }
    }
    found.sort();
    found
}

/// The project's files, in the right column: folders that unfold, the files Pi changed marked with their +/−; a click
/// opens a file over the conversation.
pub fn tree(ui: &mut egui::Ui, folder: &Path, changed: &[(PathBuf, usize, usize, String)], current: Option<&Path>) {
    let id = egui::Id::NULL.with(("file_tree", folder));
    let mut state: Tree = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let mut hidden: bool = ui.data(|d| d.get_temp(hidden_id())).unwrap_or(false);
    let t = style::theme(ui);
    let now = ui.input(|i| i.time);
    // Read again every RELIST seconds: no refresh button to think of.
    if now - state.listed_at > RELIST {
        state.listed.clear();
        state.listed_at = now;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(RELIST));
    let mut flip = false;
    let (icon, hint) =
        if hidden { (icons::EYE, "Hide hidden files and folders") } else { (icons::EYE_OFF, "Show hidden files and folders") };
    super::info::head(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(style::image(icons::SEARCH, 14.0).tint(t.dim));
            ui.add(
                egui::TextEdit::singleline(&mut state.filter)
                    .id(id.with("filter"))
                    .hint_text("Find a file")
                    .frame(egui::Frame::NONE)
                    .background_color(Color32::TRANSPARENT)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(f32::INFINITY),
            );
        },
        |ui| flip = style::icon_button(ui, icon, hint, hidden).clicked(),
    );
    if flip {
        hidden = !hidden;
        ui.data_mut(|d| d.insert_temp(hidden_id(), hidden));
        state.listed.clear();
    }
    ui.add_space(4.0);
    let mut open_file = None;
    let row_h = 26.0;
    let mut row = |ui: &mut egui::Ui, depth: usize, path: &Path, name: &str, is_dir: bool, open: bool| -> egui::Response {
        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::click());
        // Scrolled out of sight (an unfolded node_modules): its place kept, nothing laid out.
        if !ui.is_rect_visible(rect) {
            return r;
        }
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, name));
        style::focus_ring(ui, &r, rect);
        let lit = style::hover_fade(ui, &r, r.hovered());
        let selected = current.is_some_and(|c| c == path);
        if selected {
            ui.painter().rect_filled(rect, style::radius(ui).min(6), t.tint(t.accent, 0.12));
        } else if lit > 0.0 {
            ui.painter().rect_filled(rect, style::radius(ui).min(6), t.wash(0.05 * lit));
        }
        let mut x = rect.left() + 6.0 + depth as f32 * 14.0;
        let mid = rect.center().y;
        if is_dir {
            let chevron = egui::Rect::from_center_size(egui::pos2(x + 6.0, mid), egui::vec2(12.0, 12.0));
            let icon = if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT };
            style::paint_icon(ui, icon, chevron, 12.0, t.dim);
        }
        x += 16.0;
        let icon = if is_dir { if open { icons::FOLDER_OPEN } else { icons::FOLDER } } else { file_icon(path) };
        let tint = if is_dir { t.dim } else { kind_color(path, &t) };
        style::paint_icon(ui, icon, egui::Rect::from_center_size(egui::pos2(x + 7.0, mid), egui::vec2(14.0, 14.0)), 14.0, tint);
        x += 22.0;
        let mut right = rect.right() - 8.0;
        let font = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let counts = changed.iter().find(|c| c.0 == path).map(|(_, a, r, by)| (*a, *r, by));
        // A folder that holds a changed file: a dot. The file: its lines, or who wrote it when they are not counted.
        if counts.is_none() && is_dir && changed.iter().any(|c| c.0.starts_with(path)) {
            ui.painter().circle_filled(egui::pos2(right - 3.0, mid), 2.5, t.dim);
            right -= 12.0;
        } else if let Some((0, 0, by)) = counts {
            let words = if by.is_empty() { "changed".to_owned() } else { format!("by {by}") };
            let g = ui.painter().layout_no_wrap(words, small.clone(), t.dim);
            right -= g.size().x;
            ui.painter().galley(egui::pos2(right, mid - g.size().y / 2.0), g, t.dim);
            right -= 6.0;
        } else if let Some((a, r, _)) = counts {
            for (text, color) in [(format!("−{r}"), t.red), (format!("+{a}"), t.green)] {
                let g = ui.painter().layout_no_wrap(text, small.clone(), color);
                right -= g.size().x;
                ui.painter().galley(egui::pos2(right, mid - g.size().y / 2.0), g, color);
                right -= 4.0;
            }
        }
        let g = style::file_name(ui, name, font, if selected { t.fg } else { style::mix(t.dim, t.fg, 0.85) }, right - x - 4.0);
        ui.painter().galley(egui::pos2(x, mid - g.size().y / 2.0), g, t.fg);
        r
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let filter = state.filter.trim().to_owned();
    if !filter.is_empty() {
        // Walked on a thread when the words change, or now and then: a large repository takes seconds. `mine` in the
        // key: what a walk stopped halfway found is not the answer when the same words come back.
        use std::sync::atomic::Ordering::Relaxed;
        if state.searched != filter {
            state.searched.clone_from(&filter);
            SEARCH.fetch_add(1, Relaxed);
        }
        let (mine, root, words) = (SEARCH.load(Relaxed), folder.to_path_buf(), filter.clone());
        let walk = move || find(&root, &words, hidden, WALK_MAX, || SEARCH.load(Relaxed) == mine);
        let found = super::from_disk(ui.ctx(), ("find", folder, &filter, hidden, mine), REFIND, walk);
        if found.as_ref().is_none_or(Vec::is_empty) {
            let said = if found.is_some() { "No file by that name." } else { "Looking…" };
            ui.label(RichText::new(said).small().color(t.dim));
        }
        for path in found.unwrap_or_default() {
            let rel = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            if row(ui, 0, &path, &rel, false, false).clicked() {
                open_file = Some(path);
            }
        }
    } else {
        // Depth first, from the folder: each unfolded folder's listing under its row.
        let mut toggle = None;
        let items = state.listed.entry(folder.to_path_buf()).or_insert_with(|| list(folder, hidden)).clone();
        if items.is_empty() {
            ui.label(RichText::new("Empty folder.").small().color(t.dim));
        }
        draw_open(ui, &mut state, &mut row, folder, 0, items, hidden, &mut toggle, &mut open_file);
        if let Some(p) = toggle
            && !state.open.remove(&p)
        {
            state.open.insert(p);
        }
    }
    if let Some(p) = open_file {
        request(ui.ctx(), p, None);
    }
    ui.data_mut(|d| d.insert_temp(id, state));
}

/// An unfolded folder's rows, and its unfolded folders' under each, recursively.
#[allow(clippy::too_many_arguments)]
fn draw_open(
    ui: &mut egui::Ui,
    state: &mut Tree,
    row: &mut impl FnMut(&mut egui::Ui, usize, &Path, &str, bool, bool) -> egui::Response,
    dir: &Path,
    depth: usize,
    items: Vec<(String, bool)>,
    hidden: bool,
    toggle: &mut Option<PathBuf>,
    open_file: &mut Option<PathBuf>,
) {
    for (name, is_dir) in items {
        let path = dir.join(&name);
        let open = is_dir && state.open.contains(&path);
        if row(ui, depth, &path, &name, is_dir, open).clicked() {
            if is_dir {
                *toggle = Some(path.clone());
            } else {
                *open_file = Some(path.clone());
            }
        }
        if open {
            let kids = state.listed.entry(path.clone()).or_insert_with(|| list(&path, hidden)).clone();
            draw_open(ui, state, row, &path, depth + 1, kids, hidden, toggle, open_file);
        }
    }
}

/// A file shown as a picture, by its extension.
fn is_picture(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    pier::attach::is_picture(path) || matches!(ext.as_str(), "bmp" | "svg")
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_projects_files_are_inside() {
        use super::inside_by_name;
        use std::path::Path;
        let f = Path::new("C:/work/app");
        assert!(inside_by_name(f, Path::new("src/main.rs")));
        assert!(inside_by_name(f, Path::new("src/../README.md")));
        assert!(inside_by_name(f, Path::new("C:\\Work\\App\\src\\lib.rs")));
        assert!(!inside_by_name(f, Path::new("../other/secret.txt")));
        assert!(!inside_by_name(f, Path::new("src/../../app2/x.rs")));
        assert!(!inside_by_name(f, Path::new("C:/work/app2/x.rs")));
        assert!(!inside_by_name(f, Path::new("C:/Windows/System32/drivers/etc/hosts")));
        // A network path is refused by its name alone, before anything asks the disk (and so the host).
        assert!(!inside_by_name(f, Path::new(r"\\evil.example\s\a.md")));
        assert!(!inside_by_name(f, Path::new("//evil.example/s/a.md")));
    }

    /// git says where a junction leads: a project opened through one shows its files all the same.
    #[test]
    #[cfg(windows)]
    fn a_project_opened_through_a_junction_has_its_files() {
        use super::inside;
        let dir = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("pier-junction-{}", std::process::id()));
        let dir = std::path::PathBuf::from(dir.to_string_lossy().trim_start_matches(r"\\?\"));
        std::fs::create_dir_all(dir.join("real")).unwrap();
        std::fs::write(dir.join("real/a.txt"), "a").unwrap();
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        let link = dir.join("link");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(dir.join("real")).output().unwrap();
        assert!(made.status.success());
        assert!(inside(&link, &dir.join("real/a.txt")) && inside(&link, &link.join("a.txt")));
        assert!(!inside(&link, &dir.join("b.txt")) && !inside(&link, &dir.join("real/../b.txt")));
        std::fs::remove_dir(&link).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_keeps_crlf_and_never_writes_over_an_outside_change() {
        let dir = std::env::temp_dir().join(format!("pier-file-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.bat");
        std::fs::write(&path, "one\r\ntwo\r\n").unwrap();
        let mut page = FilePage::open(path.clone(), dir.clone(), None);
        assert_eq!(page.buffer, "one\ntwo\n");
        page.buffer.push_str("three\n");
        let pages = [page];
        assert!(super::unsaved_in(&pages, &dir) && !super::unsaved_in(&pages, &dir.join("other")));
        let [mut page] = pages;
        page.save(0.0, false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\r\ntwo\r\nthree\r\n");
        assert!(!page.dirty());
        // Mixed line ends: only the line changed changes.
        std::fs::write(&path, "one\r\ntwo\nthree\n").unwrap();
        let mut mixed = FilePage::open(path.clone(), dir.clone(), None);
        mixed.buffer = mixed.buffer.replace("three", "3");
        mixed.save(0.0, false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\r\ntwo\n3\n");
        // Written by Pi while it shows: read again, unless there are edits here.
        let later = |secs| std::time::SystemTime::now() + std::time::Duration::from_secs(secs);
        std::fs::write(&path, "pi's\n").unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later(10)).unwrap();
        mixed.follow_disk(5.0);
        assert_eq!(mixed.buffer, "pi's\n");
        mixed.buffer.push_str("mine\n");
        std::fs::write(&path, "pi's again\n").unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later(20)).unwrap();
        mixed.follow_disk(10.0);
        assert!(mixed.changed_outside && mixed.buffer == "pi's\nmine\n");
        std::fs::write(&path, "one\r\ntwo\r\nthree\r\n").unwrap();
        // Someone else writes the file; your next edit is not saved over it, twice over, until you say so.
        std::fs::write(&path, "theirs\r\n").unwrap();
        page.buffer.push_str("four\n");
        page.save(0.0, false);
        assert!(page.changed_outside);
        page.save(0.0, false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs\r\n");
        page.save(0.0, true);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\r\ntwo\r\nthree\r\nfour\r\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    use super::*;

    #[test]
    fn files_are_coloured_by_their_language() {
        assert_eq!(language(Path::new("src/main.rs")), Some("rs"));
        assert_eq!(language(Path::new("App.TSX")), Some("js"));
        assert_eq!(language(Path::new("run.ps1")), Some("sh"));
        assert_eq!(language(Path::new("notes.txt")), None);
        assert!(is_markdown(Path::new("README.md")));
    }

    #[test]
    fn a_search_looks_in_the_near_folders_first() {
        let root = std::env::temp_dir().join(format!("pier-find-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("z/deep")).unwrap();
        std::fs::write(root.join("a/Target.txt"), "").unwrap();
        (0..30).for_each(|i| std::fs::write(root.join(format!("z/deep/{i}")), "").unwrap());
        assert_eq!(super::find(&root, "target", false, 10, || true), [root.join("a/Target.txt")]);
        assert!(super::find(&root, "target", false, 10, || false).is_empty(), "the words changed: it stops");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
