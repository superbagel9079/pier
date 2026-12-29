//! Two pages of the settings. Projects lists the projects. A project's own page sets how Pier shows it (name, icon,
//! colour), what Pi is told there (its instruction files), and takes it out of Pier. Everywhere holds what Pi is
//! told in every project. Pier only writes Pi's own files, so Pi reads the same without Pier.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::projects::{Look, Projects};
use pier::recent::same;
use pier::workspace::Workspace;
use std::path::{Path, PathBuf};

/// Something the page asks of the window.
pub(super) enum Action {
    /// Take this project out of Pier (none of its conversations is open).
    Remove(PathBuf),
    /// Show what Pi is told in every project.
    Everywhere,
}

fn open_id() -> egui::Id {
    egui::Id::NULL.with("projects_page_open")
}

/// Opens the settings at `folder`'s own page (the sidebar's right-click).
pub(super) fn edit(ctx: &egui::Context, folder: &Path) {
    super::settings_page::open_at(ctx, "projects");
    ctx.data_mut(|d| d.insert_temp(open_id(), Some(folder.to_path_buf())));
}

/// The projects as the sidebar lists them: those with a conversation open, then the recent ones, in the user's order.
pub(super) fn listed(ws: &Workspace, projects: &mut Projects) -> Vec<PathBuf> {
    let mut present = ws.folders();
    present.retain(|folder| !pier::recent::is_no_folder(folder));
    projects.arrange(&present)
}

/// The Projects page: the list, or the project picked in it.
pub(super) fn projects(ui: &mut egui::Ui, ws: &Workspace, projects: &mut Projects) -> Option<Action> {
    let open: Option<PathBuf> = ui.data(|d| d.get_temp::<Option<PathBuf>>(open_id())).flatten();
    let folders = listed(ws, projects);
    match open.and_then(|f| folders.iter().find(|p| same(p, &f)).cloned()) {
        Some(folder) => project(ui, ws, projects, &folder),
        None => list(ui, ws, &folders),
    }
}

/// Every project's own row first, then the projects.
fn list(ui: &mut egui::Ui, ws: &Workspace, folders: &[PathBuf]) -> Option<Action> {
    let t = style::theme(ui);
    let every = row(ui, "Every project", "What Pi is told everywhere", "", |ui, at| style::paint_icon(ui, icons::GLOBE, at, 18.0, t.dim));
    let action = every.clicked().then_some(Action::Everywhere);
    style::hairline(ui);
    if folders.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("No project yet: open a folder from a new conversation and it shows here.").small().weak());
        return action;
    }
    for folder in folders {
        let open = ws.tabs.iter().filter(|tab| same(&tab.folder, folder)).count();
        let mut detail = folder.display().to_string();
        if open > 0 {
            detail.push_str(&format!(" · {open} open"));
        }
        let of = folder.clone();
        let (missing, own) = super::from_disk(ui.ctx(), ("project row", folder), 2.0, move || {
            // What Pi is told there beyond its defaults, at the right.
            let own = files(&of).iter().filter(|f| f.path.is_file()).map(|f| f.short).collect::<Vec<_>>().join(", ");
            (!of.is_dir(), own)
        })
        .unwrap_or_default();
        if missing {
            detail.push_str(" · folder missing");
        }
        let mark = |ui: &egui::Ui, at| style::paint_folder_mark(ui.painter(), at, folder, style::radius(ui).min(5));
        if row(ui, &super::folder_name(folder), &detail, &own, mark).clicked() {
            ui.data_mut(|d| d.insert_temp(open_id(), Some(folder.clone())));
        }
        style::hairline(ui);
    }
    ui.add_space(12.0);
    ui.label(
        RichText::new("Drag projects in the sidebar to reorder them. Open a folder from a new conversation to add one.").small().weak(),
    );
    action
}

/// A row that opens a page: a mark, a name over a line on it, a word at the right.
fn row(ui: &mut egui::Ui, name: &str, detail: &str, note: &str, mark: impl FnOnce(&egui::Ui, egui::Rect)) -> egui::Response {
    let t = style::theme(ui);
    ui.spacing_mut().item_spacing.y = 0.0;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let lit = style::hover_fade(ui, &r, r.hovered());
    ui.painter().rect_filled(rect.expand2(egui::vec2(8.0, 0.0)), style::radius(ui), t.wash(0.05 * lit));
    let at = egui::Rect::from_center_size(egui::pos2(rect.left() + 11.0, rect.center().y), egui::vec2(22.0, 22.0));
    mark(ui, at);
    let left = at.right() + 12.0;
    let small = egui::TextStyle::Small.resolve(ui.style());
    let chevron = egui::Rect::from_center_size(egui::pos2(rect.right() - 7.0, rect.center().y), egui::vec2(14.0, 14.0));
    style::paint_icon(ui, icons::CHEVRON_RIGHT, chevron, 14.0, t.dim);
    let note = ui.painter().layout_no_wrap(note.to_owned(), small.clone(), t.dim);
    let end = chevron.left() - 10.0 - note.size().x;
    ui.painter().galley(egui::pos2(end, rect.center().y - note.size().y / 2.0), note, t.dim);
    let room = (end - 16.0 - left).max(40.0);
    let line = |text: &str, font, color, y: f32| {
        let g = style::faded(ui, text, font, color, room);
        ui.painter().galley(egui::pos2(left, rect.center().y + y - g.size().y / 2.0), g, color);
    };
    line(name, egui::TextStyle::Body.resolve(ui.style()), t.fg, -9.0);
    line(detail, small, t.dim, 10.0);
    style::focus_ring(ui, &r, rect.expand2(egui::vec2(8.0, 0.0)));
    r
}

/// A project's own page.
fn project(ui: &mut egui::Ui, ws: &Workspace, projects: &mut Projects, folder: &Path) -> Option<Action> {
    let t = style::theme(ui);
    let mut look = pier::projects::look_of(folder).unwrap_or_else(|| Look { folder: folder.to_path_buf(), ..Look::default() });
    let before = look.clone();
    let own_name = pier::text::file_name(folder);
    let shown = look.name.clone().unwrap_or_else(|| own_name.clone());

    // Back, the mark as it is now, the name, and the folder at the right.
    ui.horizontal(|ui| {
        if style::icon_button(ui, icons::ARROW_LEFT, "All projects", false).clicked() {
            ui.data_mut(|d| d.insert_temp::<Option<PathBuf>>(open_id(), None));
        }
        let (mark, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
        let picture = look.picture_path();
        style::paint_project_mark_as(
            ui.painter(),
            mark,
            &shown,
            style::radius(ui).min(6),
            look.color,
            look.icon.as_deref(),
            picture.as_deref(),
        );
        ui.label(RichText::new(&shown).heading());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if style::icon_button(ui, icons::FOLDER_OPEN, &format!("Open {} in Explorer", folder.display()), false).clicked() {
                let _ = super::open_in_editor(folder);
            }
        });
    });
    ui.label(RichText::new(folder.display().to_string()).weak());
    style::section(ui, "Look", true);
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        line(ui, "Name", "", |ui| {
            // What is typed is kept as typed while the field has focus (a space at the end, the folder's own name
            // on its way to another); the name itself is set from it, trimmed.
            let buffer_id = egui::Id::NULL.with(("project name field", folder));
            let mut name = ui.data(|d| d.get_temp::<String>(buffer_id)).unwrap_or_else(|| look.name.clone().unwrap_or_default());
            let field = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .hint_text(&own_name)
                    .desired_width(200.0)
                    .background_color(t.wash(0.06))
                    .margin(egui::vec2(8.0, 6.0)),
            );
            if field.changed() {
                let trimmed = name.trim();
                look.name = (!trimmed.is_empty() && trimmed != own_name).then(|| trimmed.to_owned());
            }
            if field.has_focus() {
                ui.data_mut(|d| d.insert_temp(buffer_id, name));
            } else {
                ui.data_mut(|d| d.remove::<String>(buffer_id));
            }
        });
        style::hairline(ui);
        mark_picker(ui, &mut look, &shown);
        style::hairline(ui);
        line(ui, "Colour", "", |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for c in style::PROJECT_COLORS.iter().rev() {
                let (rect, r) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                let on = look.color == Some(*c);
                ui.painter().circle_filled(rect.center(), 9.0, style::project_tone(*c, &t));
                if on {
                    ui.painter().circle_stroke(rect.center(), 11.0, egui::Stroke::new(1.5, t.fg));
                }
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    look.color = Some(*c);
                }
            }
            if ui.add(egui::Button::selectable(look.color.is_none(), "Auto")).clicked() {
                look.color = None;
            }
        });
    });

    style::section(ui, "How Pi works here", true);
    ui.add_space(6.0);
    super::addons_page::trust_line(ui, folder);
    check(ui, &mut look);
    if look != before {
        projects.set_look(look);
    }
    instructions(ui, &files(folder), "this project");

    ui.add_space(26.0);
    let open = ws.tabs.iter().filter(|tab| same(&tab.folder, folder)).count();
    // Armed only while the page stays in sight: leaving it (Back, another page, the settings closed) disarms it.
    let confirm_id = egui::Id::NULL.with(("remove project", folder));
    let frame = ui.ctx().cumulative_frame_nr();
    let confirming = ui.data(|d| d.get_temp::<u64>(confirm_id)).is_some_and(|at| at + 1 >= frame);
    if confirming {
        ui.data_mut(|d| d.insert_temp(confirm_id, frame));
    }
    let mut action = None;
    style::hairline(ui);
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        let help = if open > 0 {
            "Close its conversations first."
        } else {
            "Its files, instructions and conversations stay: opening the folder again brings it back as it was."
        };
        line(ui, "Remove from Pier", help, |ui| {
            if open > 0 {
                ui.add_enabled(false, egui::Button::new("Remove")).tip(format!("{} open in it", pier::text::count(open, "conversation")));
            } else if confirming {
                if ui.add(style::danger(ui, "Remove")).clicked() {
                    action = Some(Action::Remove(folder.to_path_buf()));
                    ui.data_mut(|d| {
                        d.remove::<u64>(confirm_id);
                        d.insert_temp::<Option<PathBuf>>(open_id(), None);
                    });
                }
                if ui.add(style::button(ui, "Cancel")).clicked() {
                    ui.data_mut(|d| d.remove::<u64>(confirm_id));
                }
            } else if ui.add(egui::Button::new(RichText::new("Remove").color(t.red))).clicked() {
                ui.data_mut(|d| d.insert_temp(confirm_id, frame));
            }
        });
    });
    action
}

/// The command run after Pi's changes. Kept once saved only: half typed, it could be run.
fn check(ui: &mut egui::Ui, look: &mut Look) {
    let t = style::theme(ui);
    let id = egui::Id::NULL.with(("project check", &look.folder));
    let help = "When Pi has changed files and is done, Pier runs this command here, without asking. If it fails, Pi gets what it \
                printed and fixes it, twice at most. Empty: no check.";
    let likely = pier::find::likely(&look.folder);
    let hint = format!("For example {}", if likely.is_empty() { "npm test" } else { likely });
    line(ui, "Check after changes", help, |ui| {
        let kept = look.check.clone().unwrap_or_default();
        let mut typed = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| kept.clone());
        let field = egui::TextEdit::singleline(&mut typed)
            .hint_text(hint)
            .font(egui::TextStyle::Monospace)
            .desired_width(200.0)
            .background_color(t.wash(0.06))
            .margin(egui::vec2(8.0, 6.0));
        let field = ui.add(field);
        let changed = typed.trim() != kept;
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if changed && (ui.add(style::primary(ui, "Save")).clicked() || enter) {
            look.check = Some(typed.trim().to_owned()).filter(|c| !c.is_empty());
            ui.data_mut(|d| d.remove::<String>(id));
        } else {
            ui.data_mut(|d| d.insert_temp(id, typed));
        }
    });
}

/// What the mark shows: its first letter, one of the icons, or a picture of the user's. All drawn the same size.
fn mark_picker(ui: &mut egui::Ui, look: &mut Look, shown: &str) {
    let t = style::theme(ui);
    ui.add_space(10.0);
    ui.label("Icon");
    ui.add_space(8.0);
    let plain = look.picture.is_none();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        let letter = shown.trim_start_matches(['~', '/', '\\', '.']).chars().next().unwrap_or('?').to_uppercase().to_string();
        if cell(ui, "Its first letter", plain && look.icon.is_none(), |p, rect, color| {
            let font = egui::FontId::new(15.0, style::bold());
            p.text(rect.center(), egui::Align2::CENTER_CENTER, &letter, font, color);
        })
        .clicked()
        {
            changed = true;
            set_picture(look, None);
            look.icon = None;
        }
        for (key, icon, what) in style::PROJECT_ICONS {
            let on = plain && look.icon.as_deref() == Some(*key);
            if cell(ui, what, on, |p, rect, color| {
                let size = egui::vec2(16.0, 16.0);
                if let Ok(egui::load::TexturePoll::Ready { texture }) = style::image(*icon, 16.0).load_for_size(p.ctx(), size) {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    p.image(texture.id, egui::Rect::from_center_size(rect.center(), size), uv, color);
                }
            })
            .clicked()
            {
                changed = true;
                set_picture(look, None);
                look.icon = Some((*key).to_owned());
            }
        }
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let label = if plain { "Choose a picture…" } else { "Another picture…" };
        if ui.add(egui::Button::image_and_text(style::image(icons::IMAGE_PLUS, 14.0).tint(t.dim), label)).clicked()
            && let Some(source) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg", "bmp"]).pick_file()
        {
            match pier::projects::import_picture(&source) {
                Ok(name) => {
                    changed = true;
                    set_picture(look, Some(name));
                }
                Err(e) => {
                    ui.data_mut(|d| d.insert_temp(picture_error_id(shown), e));
                }
            }
        }
        if !plain && ui.add(style::button(ui, "Remove the picture")).clicked() {
            changed = true;
            set_picture(look, None);
        }
        // Wrapped beside the button: one long line would push the card past the page's right margin.
        let hint = format!(
            "Square, {0} × {0} px or larger; PNG, JPEG or BMP. Another shape is cut to its middle square.",
            pier::projects::PICTURE_SIDE
        );
        ui.add(egui::Label::new(RichText::new(hint).small().weak()).wrap());
    });
    // Another choice made since: why the last picture failed no longer matters.
    if changed {
        ui.data_mut(|d| d.remove::<String>(picture_error_id(shown)));
    }
    if let Some(e) = ui.data(|d| d.get_temp::<String>(picture_error_id(shown))) {
        style::notice(ui, t.red, &e, |_| ());
    }
    ui.add_space(10.0);
}

fn picture_error_id(shown: &str) -> egui::Id {
    egui::Id::NULL.with(("project picture error", shown))
}

/// Sets the look's picture, deleting the one it replaces.
fn set_picture(look: &mut Look, picture: Option<String>) {
    if look.picture != picture
        && let Some(old) = look.picture.take()
    {
        pier::projects::drop_picture(&old);
    }
    look.picture = picture;
}

/// One choice of the picker: a square as big as an icon button, tinted when it is the one chosen.
fn cell(ui: &mut egui::Ui, hint: &str, on: bool, paint: impl FnOnce(&egui::Painter, egui::Rect, egui::Color32)) -> egui::Response {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let lit = style::hover_fade(ui, &r, r.hovered());
    let fill = if on { t.wash(0.14) } else { t.wash(0.08 * lit) };
    ui.painter().rect_filled(rect, style::radius(ui), fill);
    let color = if on { t.fg } else { style::mix(t.dim, t.fg, lit) };
    paint(ui.painter(), rect, color);
    r.tip(hint)
}

/// The page of what Pi is told in every project; `true` for back to the projects.
pub(super) fn everywhere(ui: &mut egui::Ui) -> bool {
    let dir = pier::pi::config::agent_dir();
    let back = ui.horizontal(|ui| {
        let back = style::icon_button(ui, icons::ARROW_LEFT, "All projects", false).clicked();
        ui.label(RichText::new("Every project").heading());
        back
    });
    ui.add_space(16.0);
    instructions(ui, &files_in(&dir, &dir, true), "every project");
    ui.add_space(12.0);
    ui.label(RichText::new("Pi reads these first, then the project's own. A project's prompt file replaces the one here.").small().weak());
    back.inner
}

/// One of Pi's instruction files.
struct File {
    path: PathBuf,
    /// Its name, for the list.
    short: &'static str,
    /// The segmented control's label.
    label: &'static str,
    help: &'static str,
}

fn files(folder: &Path) -> [File; 3] {
    files_in(folder, &folder.join(".pi"), false)
}

/// The three files: instructions in `context`, the prompt's addition and replacement in `config`. `everywhere`: the
/// agent folder's, read in every project.
fn files_in(context: &Path, config: &Path, everywhere: bool) -> [File; 3] {
    // The file Pi reads is the one edited: AGENTS.override.md over all, else AGENTS.md, else a CLAUDE.md where
    // there is no AGENTS.md (not a second file beside it).
    let (path, short) = if context.join("AGENTS.override.md").is_file() {
        (context.join("AGENTS.override.md"), "AGENTS.override.md")
    } else {
        match context.join("CLAUDE.md") {
            claude if claude.is_file() && !context.join("AGENTS.md").is_file() => (claude, "CLAUDE.md"),
            _ => (context.join("AGENTS.md"), "AGENTS.md"),
        }
    };
    [
        File {
            path,
            short,
            label: "Instructions",
            help: if everywhere {
                "Read at the start of every conversation in every project, before the project's own: how you work, what \
                 to avoid."
            } else {
                "Read at the start of every conversation here, after the instructions from everywhere: conventions, \
                 commands, what to avoid."
            },
        },
        File {
            path: config.join("APPEND_SYSTEM.md"),
            short: "APPEND_SYSTEM.md",
            label: "Add to the prompt",
            help: "Added at the end of Pi's system prompt: rules it holds to more firmly than instructions.",
        },
        File {
            path: config.join("SYSTEM.md"),
            short: "SYSTEM.md",
            label: "Replace the prompt",
            help: "Replaces Pi's whole system prompt, its description of its tools included. For experts: Pi may work \
                   worse without its own.",
        },
    ]
}

/// A file being edited: its text, and the text on disk to tell what changed.
#[derive(Clone)]
struct Draft {
    text: String,
    saved: String,
    error: Option<String>,
    /// The file is there but could not be read (not UTF-8, locked): nothing may be saved over it.
    unreadable: bool,
    /// When the disk was last read (seconds of the window's clock).
    read_at: f64,
}

/// How often an untouched file is read again (Pi may write it too).
const REREAD: f64 = 2.0;

/// The instructions being edited and not saved, wherever their page is: Pier asks about them before it closes.
fn unsaved_id() -> egui::Id {
    egui::Id::NULL.with("instructions not saved")
}

fn draft_id(path: &Path) -> egui::Id {
    egui::Id::NULL.with(("instructions draft", path))
}

fn unsaved_paths(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.data(|d| d.get_temp(unsaved_id())).unwrap_or_default()
}

/// The names of the instructions edited and not saved.
pub(super) fn unsaved(ctx: &egui::Context) -> Vec<String> {
    unsaved_paths(ctx).iter().map(|p| pier::text::file_name(p)).collect()
}

/// Saves them all; which one could not be, and why.
pub(super) fn save_all(ctx: &egui::Context, now: f64) -> Result<(), String> {
    let mut all = Ok(());
    for path in unsaved_paths(ctx) {
        if let Some(mut draft) = ctx.data(|d| d.get_temp::<Draft>(draft_id(&path))) {
            draft.save(&path, now);
            if let Some(e) = &draft.error {
                all = Err(format!("{}: {e}", path.display()));
            }
            draft.keep(ctx, &path);
        }
    }
    all
}

impl Draft {
    fn changed(&self) -> bool {
        self.text != self.saved && !self.unreadable
    }

    fn keep(self, ctx: &egui::Context, path: &Path) {
        let mut paths = unsaved_paths(ctx);
        paths.retain(|p| p != path);
        if self.changed() {
            paths.push(path.to_path_buf());
        }
        ctx.data_mut(|d| {
            d.insert_temp(unsaved_id(), paths);
            d.insert_temp(draft_id(path), self);
        });
    }

    /// Writes it, unless the file is no longer what was read: Pi, or another program, wrote it since.
    fn save(&mut self, path: &Path, now: f64) {
        let disk = Self::read(path, now);
        if disk.unreadable || disk.saved != self.saved {
            let why = "Pi or another program changed this file. Copy your text, then press Revert to load it.";
            self.error = Some(disk.error.unwrap_or_else(|| why.to_owned()));
            return;
        }
        match write(path, &self.text) {
            Ok(()) => *self = Self::read(path, now),
            Err(e) => self.error = Some(e),
        }
    }

    fn read(path: &Path, now: f64) -> Self {
        match std::fs::read_to_string(path) {
            Ok(saved) => Self { text: saved.clone(), saved, error: None, unreadable: false, read_at: now },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Self { text: String::new(), saved: String::new(), error: None, unreadable: false, read_at: now }
            }
            Err(e) => Self {
                text: String::new(),
                saved: String::new(),
                error: Some(format!("{} can't be read here ({e}); it is left as it is.", path.display())),
                unreadable: true,
                read_at: now,
            },
        }
    }
}

/// The three files of a place: which one (a segmented control), what it does, its text, and Save. Saving empty
/// deletes the file, so Pi goes back to its own (an empty SYSTEM.md would leave it with no prompt at all).
fn instructions(ui: &mut egui::Ui, files: &[File; 3], place: &str) {
    let t = style::theme(ui);
    // Keyed by the place's own prompt file, which does not move (the instructions may: AGENTS.md, CLAUDE.md).
    let which_id = egui::Id::NULL.with(("instructions file", &files[2].path));
    let mut which: usize = ui.data(|d| d.get_temp(which_id)).unwrap_or(0);
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        let options: Vec<(usize, &str)> = files.iter().enumerate().map(|(i, f)| (i, f.label)).collect();
        style::segmented(ui, &mut which, &options);
        let file = &files[which];
        ui.add_space(8.0);
        ui.label(RichText::new(file.help).small().weak());
        ui.add_space(8.0);
        let now = ui.input(|i| i.time);
        let kept = ui.data(|d| d.get_temp::<Draft>(draft_id(&file.path)));
        // Untouched, it follows the disk; being edited, it is left alone.
        let mut draft = match kept {
            Some(d) if d.changed() || now - d.read_at < REREAD => d,
            _ => Draft::read(&file.path, now),
        };
        let hint = match which {
            0 => format!("## Conventions\n- How Pi should work in {place}…"),
            1 => "- A rule Pi must always follow…".to_owned(),
            _ => "You are…".to_owned(),
        };
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        ui.add(
            egui::TextEdit::multiline(&mut draft.text)
                .id_salt(("instructions editor", &file.path))
                .interactive(!draft.unreadable)
                .font(font.clone())
                .desired_rows(10)
                .desired_width(f32::INFINITY)
                // Room around the text, as much above as on the side: tight at the top, it read as too high.
                .margin(egui::Margin::symmetric(12, 10))
                // In the editor's own font: a hint in another sits off the cursor's line.
                .hint_text(RichText::new(hint).font(font).color(t.dim))
                .background_color(t.wash(0.04)),
        );
        ui.add_space(8.0);
        let changed = draft.changed();
        let save_keys = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
        let exists = file.path.is_file();
        let status = match (changed, exists) {
            _ if draft.unreadable => "Can't be read",
            (true, _) => "Not saved",
            (false, true) => "Saved",
            (false, false) => "No file: Pi uses its own",
        };
        let path = |ui: &mut egui::Ui| {
            let (spot, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            style::paint_icon(ui, icons::FILE, spot, 14.0, t.dim);
            ui.label(RichText::new(file.path.display().to_string()).small().weak());
        };
        style::sides(ui, style::CONTROL_H, path, |ui| {
            let save = ui.add_enabled(changed, style::primary(ui, "Save")).tip("Ctrl+S").clicked() || (save_keys && changed);
            if changed && ui.add(style::button(ui, "Revert")).clicked() {
                draft = Draft::read(&file.path, now);
            }
            ui.label(RichText::new(status).small().color(if changed { t.accent } else { t.dim }));
            if save {
                draft.save(&file.path, now);
            }
        });
        if let Some(e) = &draft.error {
            style::notice(ui, t.red, e, |_| ());
        }
        draft.keep(ui.ctx(), &file.path);
    });
    ui.data_mut(|d| d.insert_temp(which_id, which));
}

/// Writes `text` to `path` (its folder made if needed), or deletes the file when `text` is blank.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    if text.trim().is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(said(e)),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(said)?;
    }
    // A link is followed (its target is written), and a Windows file keeps its line ends on the lines added too.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let windows = std::fs::read_to_string(&target).is_ok_and(|t| t.contains("\r\n"));
    let text = if windows { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text.to_owned() };
    pier::files::write_atomic(&target, text.as_bytes()).map_err(said)
}

/// A line of the page: what it is on the left, its control on the right.
fn line(ui: &mut egui::Ui, title: &str, help: &str, control: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::NULL.with(("project line", title));
    style::setting_row(ui, id, 46.0, 360.0, |ui| style::named(ui, title, help), control);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_blank_deletes_the_file_and_text_makes_its_folder() {
        let dir = std::env::temp_dir().join(format!("pier-instructions-{}", std::process::id()));
        let file = dir.join(".pi").join("SYSTEM.md");
        write(&file, "You are careful.").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "You are careful.");
        std::fs::write(&file, "one\r\n").unwrap();
        let mut draft = Draft::read(&file, 0.0);
        draft.text.push_str("two\n");
        std::fs::write(&file, "theirs\r\n").unwrap();
        draft.save(&file, 0.0);
        assert!(draft.error.is_some() && std::fs::read(&file).unwrap() == b"theirs\r\n", "someone else's change is not written over");
        let mut draft = Draft::read(&file, 0.0);
        draft.text.push_str("mine\n");
        draft.save(&file, 0.0);
        assert!(!draft.changed() && std::fs::read(&file).unwrap() == b"theirs\r\nmine\r\n", "one kind of line end");
        write(&file, "  \n").unwrap();
        assert!(!file.exists(), "blank: Pi goes back to its own prompt");
        write(&file, "").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
