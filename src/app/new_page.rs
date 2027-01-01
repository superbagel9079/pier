//! The "New conversation" page: where Pi works (the folder, or a copy of it), the first message, what there is to do
//! there. Also the screen with no conversation open.

use super::sidebar::Last;
use super::style::Tip;
use super::{PierApp, folder_name, icons, menu, pick_folder, style, waker};
use eframe::egui::{self, RichText};
use pier::forge::Forge;
use pier::session::transcript::MODES;
use pier::workspace::Launch;
use std::path::PathBuf;

type Making = std::sync::mpsc::Receiver<Result<Vec<PathBuf>, String>>;

#[derive(Default)]
pub struct NewPage {
    pub folder: Option<PathBuf>,
    pub text: String,
    /// `provider/id` to start with; `None`: Pi's default (Settings › Models).
    pub model: Option<String>,
    pub thinking: Option<String>,
    /// The preset picked: its tools and instructions; its model and thinking are in the two above, to be changed.
    pub preset: Option<pier::presets::Preset>,
    /// The permission mode to start in (a `MODES` key); `None`: Supervised.
    pub mode: Option<&'static str>,
    /// Pictures pasted, dropped or picked: they go with the first message.
    pub images: Vec<pier::attach::Image>,
    /// Pictures on their way there.
    pub preparing: pier::attach::Preparing,
    /// Files and folders named to Pi with the first message (`@path`).
    /// By their whole path until it starts: its folder may still change.
    pub attached: Vec<pier::attach::Attached>,
    /// Work in a new git worktree of the folder, started from this branch; `None`: in the folder itself.
    pub worktree: Option<String>,
    /// A second model gets the same request, to compare: its model and thinking level, as `model` and `thinking`.
    pub against: Option<(Option<String>, Option<String>)>,
    /// The second model's worktree, once made.
    pub twin_folder: Option<PathBuf>,
    /// The worktree on its way (two to compare), and the folder it is a copy of: the conversation starts in it once made.
    pub making: Option<(PathBuf, Making)>,
    /// A project on its way from GitHub (its name), and the folder it will be in. Another folder chosen meanwhile stays.
    pub downloading: Option<(String, std::sync::mpsc::Receiver<Result<PathBuf, String>>)>,
    /// Why a picture could not be added, the worktree not made, or the project not downloaded.
    pub problem: Option<String>,
}

const WIDTH: f32 = 560.0;

impl NewPage {
    /// Files and folders picked or dropped: pictures go with the message, the rest is named to Pi.
    fn attach(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for path in paths {
            if pier::attach::is_picture(&path) {
                self.preparing.add(move || pier::attach::Image::from_file(&path));
            } else {
                self.attached.push(pier::attach::Attached::whole(&path, path.is_dir()));
            }
        }
    }

    /// The conversation starts with `preset`, or without it when it is the one in use.
    pub fn use_preset(&mut self, preset: pier::presets::Preset) {
        if self.preset.as_ref() == Some(&preset) {
            (self.preset, self.model, self.thinking) = (None, None, None);
            return;
        }
        (self.model, self.thinking) = (preset.model.clone(), preset.thinking.clone());
        if let Some(folder) = &preset.cwd {
            self.folder = Some(folder.clone());
        }
        self.preset = Some(preset);
    }

    /// The page with what was written on it when Pier stopped.
    pub(super) fn written(left: &pier::left::Page) -> Self {
        Self { folder: left.folder.clone().filter(|f| f.is_dir()), text: left.text.clone(), ..Default::default() }
    }

    /// Nothing written or added: leaving the page loses nothing.
    pub fn blank(&self) -> bool {
        self.text.trim().is_empty() && !self.has_additions()
    }

    /// Something beside its words: pictures, files, a worktree on its way.
    pub(super) fn has_additions(&self) -> bool {
        !self.images.is_empty()
            || !self.attached.is_empty()
            || self.preparing.left() > 0
            || self.making.is_some()
            || self.downloading.is_some()
    }

    /// Whether the worktree asked for has just been made: the page's folder is it now, and the conversation can start.
    pub(super) fn made(&mut self) -> bool {
        let Some(made) = self.making.as_ref().and_then(|(_, made)| made.try_recv().ok()) else { return false };
        let from = self.making.take().map(|(from, _)| from).unwrap_or_default();
        match made {
            Ok(folders) => {
                let mut folders = folders.into_iter();
                let folder = folders.next();
                if let Some(folder) = &folder {
                    self.attached = in_copy(&self.attached, &from, folder);
                }
                (self.folder, self.worktree, self.twin_folder) = (folder, None, folders.next());
                true
            }
            Err(e) => {
                self.problem = Some(e);
                false
            }
        }
    }

    /// Downloads `from` inside `into`, in the background; it is the page's folder once there.
    fn download(&mut self, ctx: &egui::Context, from: pier::git::Address, into: PathBuf) {
        let (tx, rx) = std::sync::mpsc::channel();
        (self.downloading, self.folder, self.worktree, self.problem) = (Some((from.name.clone(), rx)), None, None, None);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pier::git::download(&from, &into));
            ctx.request_repaint();
        });
    }

    fn downloaded(&mut self) {
        let Some(done) = self.downloading.as_ref().and_then(|(_, rx)| rx.try_recv().ok()) else { return };
        self.downloading = None;
        match done {
            Ok(folder) => self.folder = self.folder.take().or(Some(folder)),
            Err(e) => self.problem = Some(e),
        }
    }

    /// The page of the second model, when two are compared: the same request, in its own copy. Without one, both work in
    /// the same folder, so neither may change it.
    fn twin(&mut self) -> Option<NewPage> {
        let (model, thinking) = self.against.take()?;
        let folder = self.twin_folder.take();
        if folder.is_none() {
            self.mode = Some(READ_ONLY);
        }
        let attached = match (&self.folder, &folder) {
            (Some(from), Some(to)) => in_copy(&self.attached, from, to),
            _ => self.attached.clone(),
        };
        Some(NewPage {
            folder: folder.or(self.folder.clone()),
            text: self.text.clone(),
            model,
            thinking,
            preset: self.preset.clone(),
            mode: self.mode,
            images: self.images.clone(),
            attached,
            ..Default::default()
        })
    }

    /// What is missing before two models can be compared, in words.
    fn not_comparable(&self) -> Option<&'static str> {
        let against = self.against.as_ref()?;
        if (&self.model, &self.thinking) == (&against.0, &against.1) {
            Some("Choose two different models, or thinking levels")
        } else if self.blank() {
            Some("Write what both should do")
        } else if self.preparing.left() > 0 {
            Some("A picture is on its way")
        } else if self.worktree.is_none() && self.mode != Some(READ_ONLY) {
            Some("Reading the folder")
        } else {
            None
        }
    }

    /// What was written and added, in `tab`'s message box.
    fn give(self, tab: &mut pier::workspace::Tab) {
        tab.attached = self.attached.iter().map(|a| a.within(&tab.folder)).collect();
        (tab.input, tab.images, tab.preparing) = (self.text, self.images, self.preparing);
    }
}

/// The mode in which Pi changes nothing.
const READ_ONLY: &str = MODES[2].0;

/// The files named to Pi, as they are in the copy `to` of `from`, when it has them.
fn in_copy(attached: &[pier::attach::Attached], from: &std::path::Path, to: &std::path::Path) -> Vec<pier::attach::Attached> {
    let moved = |a: &pier::attach::Attached| {
        let copy = to.join(a.within(from).name);
        if copy.exists() { pier::attach::Attached::whole(&copy, a.folder) } else { a.clone() }
    };
    attached.iter().map(moved).collect()
}

/// The folder picker's button: tinted as the settings' dropdowns are, a project's mark (once one is chosen), its name
/// and a chevron; lit more under the pointer and while its menu is open.
fn folder_button(ui: &mut egui::Ui, name: &str, folder: Option<&std::path::Path>) -> egui::Response {
    let paint = |ui: &egui::Ui, spot: egui::Rect, folder: &std::path::Path| {
        if pier::recent::is_no_folder(folder) {
            style::paint_icon(ui, icons::MESSAGE_SQUARE, spot, 16.0, style::theme(ui).dim);
        } else {
            style::paint_folder_mark(ui.painter(), spot, folder, style::radius(ui).min(3));
        }
    };
    place_button(ui, name, folder.map(|f| move |ui: &egui::Ui, spot| paint(ui, spot, f)))
}

/// A button that says where Pi will work: `lead` draws its mark, then its words and a chevron.
fn place_button(ui: &mut egui::Ui, name: &str, lead: Option<impl FnOnce(&egui::Ui, egui::Rect)>) -> egui::Response {
    const PAD: f32 = 10.0;
    const MARK: f32 = 16.0;
    let t = style::theme(ui);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(pier::text::shorten(name, 40), font, t.fg);
    let before = if lead.is_some() { MARK + 8.0 } else { 0.0 };
    let size = egui::vec2(PAD + before + galley.size().x + 8.0 + 14.0 + PAD, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if ui.is_rect_visible(rect) {
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let lit = 0.10 + 0.08 * style::hover_fade(ui, &response, response.hovered() || open);
        ui.painter().rect_filled(rect, style::radius(ui), t.tint(t.accent, lit));
        let mut x = rect.left() + PAD;
        if let Some(lead) = lead {
            lead(ui, egui::Rect::from_min_size(egui::pos2(x, rect.center().y - MARK / 2.0), egui::vec2(MARK, MARK)));
            x += before;
        }
        let text_y = rect.center().y - galley.size().y / 2.0;
        let text_w = galley.size().x;
        ui.painter().galley(egui::pos2(x, text_y), galley, t.fg);
        let chevron = egui::Rect::from_center_size(egui::pos2(x + text_w + 8.0 + 7.0, rect.center().y), egui::vec2(14.0, 14.0));
        style::turned_chevron(ui, response.id, 14.0).tint(t.dim).paint_at(ui, chevron);
    }
    response
}

/// A folder's path with the user's home as `~`: short enough for a menu's note.
fn home_relative(folder: &std::path::Path) -> String {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    match home.as_deref().and_then(|h| folder.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => folder.display().to_string(),
    }
}

/// What a row under the box does.
enum Act {
    OpenLastTime,
    Work(PathBuf),
    OpenFolder,
    GoOn(Last),
    Write(&'static str),
}

/// What there is to do in the place chosen, only what is true of it now: the projects to work in when there is none, else
/// the last conversation, what is not committed or the last commit. `last`: see `PierApp::last_saved`.
fn suggestions(ui: &mut egui::Ui, folder: Option<&std::path::Path>, folders: &[PathBuf], last: Option<Option<Last>>) -> Option<Act> {
    let mut act = None;
    let t = style::theme(ui);
    let Some(folder) = folder.filter(|f| !pier::recent::is_no_folder(f)) else {
        for f in folders.iter().filter(|f| !pier::recent::is_no_folder(f)).take(4) {
            let mark = |ui: &egui::Ui, spot| style::paint_folder_mark(ui.painter(), spot, f, style::radius(ui).min(3));
            let state = super::git_view::waiting(ui.ctx(), f).unwrap_or_default();
            if suggestion(ui, mark, &format!("Work in {}", folder_name(f)), &state).tip(f.display().to_string()).clicked() {
                act = Some(Act::Work(f.clone()));
            }
        }
        if suggestion(ui, |ui, spot| style::paint_icon(ui, icons::FOLDER_PLUS, spot, 14.0, t.dim), "Open a folder…", "Ctrl+O").clicked() {
            act = Some(Act::OpenFolder);
        }
        return act;
    };
    // All at once, when both are read: no row moves under the pointer.
    let (last, (changed, commit)) = (last?, super::git_view::state(ui.ctx(), folder)?);
    let icon = |icon| move |ui: &egui::Ui, spot| style::paint_icon(ui, icon, spot, 14.0, t.dim);
    ui.scope(|ui| {
        ui.multiply_opacity(super::motion::arrival(ui.ctx(), egui::Id::NULL.with("new page suggestions"), folder));
        let new_here = last.is_none();
        if let Some(last) = last {
            let words = format!("Go on with “{}”", last.title);
            if suggestion(ui, icon(icons::MESSAGE_SQUARE), &words, &last.when).tip(&last.title).clicked() {
                act = Some(Act::GoOn(last));
            }
        }
        let mut write = |ui: &mut egui::Ui, mark, words, right: &str, message| {
            if suggestion(ui, icon(mark), words, right).tip("Puts it in the message box, to send or change").clicked() {
                act = Some(Act::Write(message));
            }
        };
        if changed > 0 {
            let files = pier::text::count(changed, "file");
            write(ui, icons::FILE_DIFF, "Review what is not committed", &files, "Review my uncommitted changes");
        } else if let Some(subject) = &commit {
            write(ui, icons::GIT_BRANCH, "Explain the last commit", &pier::text::shorten(subject, 40), "Explain the last commit");
        }
        if new_here {
            write(ui, icons::FILE_TEXT, "Explain how this project is organised", "", "Explain how this project is organised");
        }
    });
    act
}

/// A row under the box, in line with the box's words: its mark, what it does, and a dim note at the right.
fn suggestion(ui: &mut egui::Ui, mark: impl FnOnce(&egui::Ui, egui::Rect), words: &str, right: &str) -> egui::Response {
    let t = style::theme(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
    let lit = style::hover_fade(ui, &response, response.hovered());
    let pressed = if response.is_pointer_button_down_on() { 0.04 } else { 0.0 };
    ui.painter().rect_filled(rect, style::radius(ui), t.wash(0.05 * lit + pressed));
    let side = f32::from(super::composer::CARD.left) + 1.0;
    let (left, y) = (rect.left() + side, rect.center().y);
    mark(ui, egui::Rect::from_center_size(egui::pos2(left + 8.0, y), egui::Vec2::splat(16.0)));
    let small = egui::TextStyle::Small.resolve(ui.style());
    let g = ui.painter().layout_no_wrap(right.to_owned(), small, t.dim);
    let end = rect.right() - side - g.size().x;
    ui.painter().galley(egui::pos2(end, y - g.size().y / 2.0), g, t.dim);
    let x = left + 26.0;
    let g = style::faded(ui, words, egui::TextStyle::Body.resolve(ui.style()), t.fg, (end - 12.0 - x).max(0.0));
    ui.painter().galley(egui::pos2(x, y - g.size().y / 2.0), g, t.fg);
    style::focus_ring(ui, &response, rect);
    response
}

/// Where Pi works: the folder as it is, or a copy of it on a branch of its own, and the branch that one starts from.
/// Nothing for a folder git does not follow: true then.
fn place_buttons(ui: &mut egui::Ui, page: &mut NewPage) -> bool {
    let folder = page.folder.as_deref().filter(|f| !pier::recent::is_no_folder(f));
    let Some(starts) = folder.map_or(Some(Vec::new()), |f| super::git_view::starts(ui.ctx(), f)) else { return false };
    if starts.is_empty() {
        page.worktree = None;
        // Two models in one folder: neither may change it.
        if page.against.is_some() {
            page.mode = Some(READ_ONLY);
        }
        return true;
    }
    if page.against.is_some() {
        if page.mode == Some(READ_ONLY) {
            page.worktree = None;
            return false;
        }
        page.worktree.get_or_insert_with(|| starts[0].clone());
    }
    // Another folder chosen since: its own branch.
    if page.worktree.as_ref().is_some_and(|b| !starts.contains(b)) {
        page.worktree = Some(starts[0].clone());
    }
    let icon = |icon| move |ui: &egui::Ui, spot| style::paint_icon(ui, icon, spot, 14.0, style::theme(ui).dim);
    let apart = page.worktree.is_some();
    let (name, mark) = if apart { ("New worktree", icons::GIT_BRANCH) } else { ("This folder", icons::FOLDER) };
    if page.against.is_none() {
        let button = place_button(ui, name, Some(icon(mark)));
        menu::under(ui, button, |ui| {
            let here = menu::Item::new("This folder").icon(icons::FOLDER).chosen(!apart).detail("Pi works right in your files");
            if here.show(ui).clicked() {
                page.worktree = None;
                ui.close();
            }
            let tree = menu::Item::new("New worktree").icon(icons::GIT_BRANCH).chosen(apart);
            if tree.detail("A copy of the last commit, on its own branch").show(ui).clicked() {
                page.worktree = page.worktree.take().or(Some(starts[0].clone()));
                ui.close();
            }
        });
    }
    let Some(from) = page.worktree.clone() else { return false };
    let button = place_button(ui, &format!("from {from}"), None::<fn(&egui::Ui, egui::Rect)>);
    let picked = menu::under(ui, button, |ui| {
        let filter_id = egui::Id::NULL.with("new worktree branch filter");
        let mut filter = (starts.len() > menu::FILTER_OVER).then(|| menu::Filter::show(ui, filter_id, "Filter branches"));
        let matching: Vec<_> = starts
            .iter()
            .filter_map(|b| match &filter {
                Some(f) => f.find(b).map(|found| (b, found)),
                None => Some((b, None)),
            })
            .collect();
        let (lit, entered) =
            filter.as_mut().map_or((usize::MAX, None), |f| f.rows(ui, matching.len(), matching.iter().position(|m| *m.0 == from)));
        let mut pick = entered.map(|n| matching[n].0.clone());
        style::scrolled(ui, egui::ScrollArea::vertical().max_height(320.0), [false, true], |ui| {
            for (n, (branch, found)) in matching.iter().enumerate() {
                let mut item = menu::Item::new(branch).chosen(**branch == from).found(found.clone());
                if filter.is_some() {
                    item = item.lit(n == lit);
                }
                let r = item.show(ui);
                if let Some(f) = &filter {
                    f.follow(ui, n, &r);
                }
                if r.clicked() {
                    pick = Some((*branch).clone());
                }
            }
        });
        if pick.is_some() {
            ui.close();
        }
        pick
    });
    if let Some(Some(branch)) = picked.1 {
        page.worktree = Some(branch);
    }
    false
}

/// Has a second model do the same, or no longer. `one_place`: both would be in one folder, so Plan was set, and goes.
fn compare_button(ui: &mut egui::Ui, page: &mut NewPage, one_place: bool) {
    let t = style::theme(ui);
    let on = page.against.is_some();
    let ink = if on { t.fg } else { t.dim };
    let icon = style::image(icons::COLUMNS_2, 14.0).tint(ink);
    let mut b = egui::Button::image_and_text(icon, RichText::new("Compare").color(ink)).min_size(egui::vec2(0.0, 32.0));
    b = if on { b.fill(t.tint(t.accent, 0.10)) } else { b.frame_when_inactive(false) };
    let r = ui.add(b).tip(if on { "One model again" } else { "Two models do the same, side by side; you keep one" });
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, "Compare"));
    if r.clicked() {
        (page.against, page.worktree) = (if on { None } else { Some(Default::default()) }, None);
        if on && one_place {
            page.mode = None;
        }
    }
}

/// What comparing does with the project, said under the box.
fn compare_words(ctx: &egui::Context, page: &NewPage) -> String {
    if page.worktree.is_none() {
        return "Both only read and answer (Plan). You then keep one.".to_owned();
    }
    let left = page.folder.as_deref().and_then(|f| super::git_view::state(ctx, f)).map_or(0, |s| s.0);
    let left = match left {
        0 => String::new(),
        1 => ", without the file not committed".to_owned(),
        n => format!(", without the {n} files not committed"),
    };
    format!("Each gets a copy of the last commit{left}. You then keep one.")
}

/// The folder: a tinted button with its mark, its name and a chevron; the menu offers the others.
fn folder_menu(ui: &mut egui::Ui, page: &mut NewPage, folders: &[PathBuf]) {
    let coming = page.downloading.as_ref().map_or("Choose a folder", |(name, _)| name).to_owned();
    let current = page.folder.as_deref().map_or(coming, folder_name);
    // Ctrl+O: the menu's last row, from anywhere on the page, not under the search or a question.
    let other = !style::covered(ui.ctx()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O));
    if other && let Some(f) = pick_folder() {
        page.folder = Some(f);
    }
    let filter_id = egui::Id::NULL.with("new_page_folder_filter");
    let trigger = folder_button(ui, &current, page.folder.as_deref());
    let (response, _) = menu::under(ui, trigger, |ui| {
        // Its projects in place of the folders, until the menu closes.
        let github = egui::Id::NULL.with("new page: from GitHub");
        let pass = ui.ctx().cumulative_pass_nr();
        if ui.data(|d| d.get_temp::<u64>(github)).is_some_and(|at| at + 1 >= pass) {
            ui.data_mut(|d| d.insert_temp(github, pass));
            return from_github(ui, page, folders);
        }
        // First, a conversation about nothing on disk: Pi gets an empty folder of Pier's.
        let none_chosen = page.folder.as_deref().is_some_and(pier::recent::is_no_folder);
        let none = menu::Item::new("No folder").chosen(none_chosen).icon(icons::MESSAGE_SQUARE).note("just talk");
        if none.show(ui).clicked() {
            page.folder = Some(pier::recent::no_folder());
            ui.close();
        }
        menu::separator(ui);
        let folders: Vec<PathBuf> = folders.iter().filter(|f| !pier::recent::is_no_folder(f)).cloned().collect();
        let names: Vec<(String, String)> = folders.iter().map(|f| (folder_name(f), home_relative(f))).collect();
        let mut filter = (folders.len() > menu::FILTER_OVER).then(|| menu::Filter::show(ui, filter_id, "Filter folders"));
        let matching: Vec<_> = names
            .iter()
            .zip(&folders)
            .filter_map(|((name, path), folder)| match &filter {
                Some(f) => f.find(name).map(|found| (name, path, folder, found)),
                None => Some((name, path, folder, None)),
            })
            .collect();
        let (lit, entered) = filter
            .as_mut()
            .map_or((usize::MAX, None), |f| f.rows(ui, matching.len(), matching.iter().position(|m| page.folder.as_ref() == Some(m.2))));
        let mut pick = entered.map(|n| matching[n].2.clone());
        if !folders.is_empty() {
            menu::heading(ui, "Recent");
        }
        super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(320.0), [false, true], |ui| {
            for (n, (name, path, folder, found)) in matching.iter().enumerate() {
                let mut item =
                    menu::Item::new(name).chosen(page.folder.as_ref() == Some(*folder)).mark(folder).note(path).found(found.clone());
                if filter.is_some() {
                    item = item.lit(n == lit);
                }
                let r = item.show(ui);
                if let Some(f) = &filter {
                    f.follow(ui, n, &r);
                }
                if r.clicked() {
                    pick = Some((*folder).clone());
                }
            }
        });
        if pick.is_some() {
            page.folder = pick;
            ui.close();
        }
        if !folders.is_empty() {
            menu::separator(ui);
        }
        // Lined up with "No folder" and the folders' marks.
        let other = menu::Item::new("Other folder…").icon(icons::FOLDER_PLUS).keys(&["Ctrl", "O"]).chosen(false);
        if other.show(ui).clicked() {
            if let Some(f) = pick_folder() {
                page.folder = Some(f);
            }
            ui.close();
        }
        if menu::Item::new("From GitHub…").icon(icons::GITHUB).chosen(false).show(ui).clicked() {
            ui.data_mut(|d| d.insert_temp(github, pass));
        }
    });
    response.tip(page.folder.as_ref().map_or_else(|| "Pi will work in this folder.".to_owned(), |f| f.display().to_string()));
}

/// Where a project is downloaded, unless another place is chosen: beside the last one worked on.
fn beside(folders: &[PathBuf]) -> PathBuf {
    let own = |f: &&PathBuf| !pier::recent::is_no_folder(f) && pier::git::copy_root(f).is_none();
    let parent = folders.iter().filter(own).filter_map(|f| f.parent()).find(|p| p.is_dir() && !p.join(".git").exists());
    let home = pier::pi::sessions::home();
    let documents = home.join("Documents");
    parent.map_or(if documents.is_dir() { documents } else { home }, PathBuf::from)
}

/// The folder menu's other face: the account's projects on GitHub to download, or any project by its address.
fn from_github(ui: &mut egui::Ui, page: &mut NewPage, folders: &[PathBuf]) {
    let into_id = egui::Id::NULL.with("new page: download into");
    let into = ui.data(|d| d.get_temp::<PathBuf>(into_id)).unwrap_or_else(|| beside(folders));
    let mut filter = menu::Filter::show(ui, egui::Id::NULL.with("new page: github filter"), "Find a project, or paste an address");
    let account = super::accounts_page::account_for(ui.ctx(), Forge::GitHub, Forge::GitHub.default_host());
    let list =
        matches!(account, Some(Some(_))).then(|| super::from_disk(ui.ctx(), "github projects", 60.0, pier::forge::projects)).flatten();
    let projects = list.as_ref().and_then(|l| l.as_ref().ok()).map_or(&[][..], |l| l);
    let matching: Vec<_> = projects.iter().filter_map(|(name, private)| Some((name, *private, filter.find(name)?))).collect();
    let pasted = pier::git::address(&filter.text).filter(|_| matching.is_empty());
    let (lit, entered) = filter.rows(ui, matching.len().max(usize::from(pasted.is_some())), None);
    let mut pick = None;
    if let Some(address) = pasted {
        let words = format!("Download {}", address.web.trim_start_matches("https://"));
        if menu::Item::new(&words).icon(icons::GIT_BRANCH).lit(true).show(ui).clicked() || entered.is_some() {
            pick = Some(address);
        }
    } else {
        match (&account, &list) {
            (Some(None), _) => {
                if menu::Item::new("Sign in to see your projects").icon(icons::GITHUB).show(ui).clicked() {
                    super::settings_page::open_at(ui.ctx(), "accounts");
                    ui.close();
                }
            }
            (_, Some(Err(e))) => menu::error(ui, e),
            (_, None) => menu::note(ui, "Reading your projects…"),
            _ if matching.is_empty() => menu::note(ui, "None of that name: paste its address"),
            _ => {}
        }
        if let Some(n) = entered {
            pick = pier::git::address(matching[n].0);
        }
        super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(320.0), [false, true], |ui| {
            for (n, (name, private, found)) in matching.iter().enumerate() {
                let note = if *private { "private" } else { "" };
                let r = menu::Item::new(name).icon(icons::GIT_BRANCH).note(note).found(found.clone()).lit(n == lit).show(ui);
                filter.follow(ui, n, &r);
                if r.clicked() {
                    pick = pier::git::address(name);
                }
            }
        });
    }
    menu::separator(ui);
    let words = format!("Into {}", home_relative(&into));
    if menu::Item::new(&words).icon(icons::FOLDER).show(ui).clicked()
        && let Some(f) = rfd::FileDialog::new().set_title("Choose where projects are downloaded").set_directory(&into).pick_folder()
    {
        ui.data_mut(|d| d.insert_temp(into_id, f));
    }
    if let Some(address) = pick {
        page.download(ui.ctx(), address, into);
        ui.close();
    }
}

impl PierApp {
    /// Draws the page in the middle column; it closes once a conversation starts (or on Escape, or the tab's ×).
    pub(super) fn new_page(&mut self, ui: &mut egui::Ui) {
        let mut cancel = false;
        let can_cancel = !self.ws.tabs.is_empty();
        let folders = self.ws.folders();
        let first = folders.first().cloned();
        // Not the Escape that closes a menu or the search, nor one typed in another field.
        let box_or_nothing = [None, Some(egui::Id::NULL.with("new conversation text"))];
        let (focus, menu_open) = style::keys_before(ui.ctx());
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape)) && box_or_nothing.contains(&focus) && !menu_open;
        let escaped = escaped && !self.new_page.as_mut().is_some_and(|p| p.preparing.drop_words());
        let (mut act, mut edit_id) = (None, None);
        let (ctrl_enter, dictation_sends) = (self.settings.send_with_ctrl_enter, self.settings.dictation_sends);
        if self.new_page.is_none() {
            let mut page = self.kept_page.take().unwrap_or_default();
            if page.downloading.is_none() {
                page.folder = page.folder.or(first);
            }
            self.new_page = Some(page);
        }
        self.new_page.as_mut().expect("made above").downloaded();
        let chosen = self.new_page.as_ref().and_then(|p| p.folder.clone()).filter(|f| !pier::recent::is_no_folder(f));
        let last = chosen.and_then(|f| self.last_saved(ui.ctx(), &f));
        let last_time = self.ws.last_time.len();
        let page = self.new_page.as_mut().expect("made above");
        let mut start = false;
        egui::CentralPanel::default().frame(style::clear(egui::Margin::symmetric(16, 0))).show(ui, |ui| {
            // No scrollbar, as on the settings page: over a material it showed as a line down the page's right.
            let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
            let mark = style::paint_mark(ui);
            let area = egui::ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(hidden).show(ui, |ui| {
                let pad = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().min(WIDTH));
                        let t = style::theme(ui);
                        // A little above the middle, and there whatever is written.
                        ui.add_space(((ui.ctx().content_rect().height() - 380.0) * 0.4).max(24.0));
                        ui.label(RichText::new("New conversation").heading());
                        ui.add_space(10.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            ui.scope(|ui| folder_menu(ui, page, &folders));
                            let one_place = place_buttons(ui, page);
                            compare_button(ui, page, one_place);
                        });
                        ui.add_space(6.0);

                        // The keys of the composer. Typed in the box only: a menu's filter, a name being changed and a
                        // question have their own Enter.
                        let box_id = egui::Id::NULL.with("new conversation text");
                        let enter = super::composer::send_key(ui, box_id, ctrl_enter);
                        let (send_key, new_line) = if ctrl_enter { ("Ctrl+Enter", "Enter") } else { ("Enter", "Shift+Enter") };
                        let (pasted, dropped) = super::composer::pasted_and_dropped(ui);
                        pasted.into_iter().for_each(|prepare| page.preparing.add(prepare));
                        page.attach(dropped);
                        while let Some(image) = page.preparing.ready() {
                            match image {
                                Ok(image) => {
                                    page.images.push(image);
                                    page.problem = None;
                                }
                                Err(e) => page.problem = Some(e),
                            }
                        }
                        let paused = super::composer::take_words(ui, &mut page.preparing, &mut page.text, box_id);
                        let enter = enter || paused && dictation_sends;
                        super::composer::look_again(ui, &page.preparing);
                        style::card(ui).inner_margin(super::composer::CARD).show(ui, |ui| {
                            super::composer::pending_row(ui, &mut page.images, &mut page.attached, &mut page.preparing);
                            if page.making.is_some() {
                                ui.label(
                                    RichText::new(if page.against.is_some() {
                                        "Making the two copies…"
                                    } else {
                                        "Making the worktree…"
                                    })
                                    .small()
                                    .weak(),
                                );
                            }
                            if let Some((name, _)) = &page.downloading {
                                ui.label(RichText::new(format!("Downloading {name}…")).small().weak());
                            }
                            if let Some(problem) = &page.problem {
                                ui.label(RichText::new(problem).small().color(t.red));
                            }
                            let r = super::composer::editor(ui, &mut page.text, box_id, "What should Pi do?", 2);
                            edit_id = Some(r.id);
                            // Only when no other field has the keys: a menu's filter, the search palette.
                            let free = ui.memory(|m| m.focused().is_none());
                            if free
                                && !super::viewer::is_open(ui.ctx())
                                && !ui.ctx().any_popup_open()
                                && ui.memory(|m| m.top_modal_layer().is_none())
                            {
                                r.request_focus();
                            }
                            // The controls of a conversation's box, with the model and thinking it starts with.
                            super::composer::controls(ui, |ui| {
                                super::catalog::models(ui.ctx()); // the accounts' names, for the label
                                let model = page.model.as_deref().map(super::catalog::model_label);
                                // The preset's name says its model too, unless another was picked over it.
                                let model = match (&page.preset, model) {
                                    (Some(p), Some(model)) if page.model != p.model => format!("{} · {model}", p.name),
                                    (Some(p), _) => p.name.clone(),
                                    (None, model) => model.unwrap_or_else(|| "Default model".to_owned()),
                                };
                                let level = page.thinking.as_deref().map(super::catalog::level_name);
                                let key = page.mode.unwrap_or(MODES[0].0);
                                let mode = MODES.iter().find(|m| m.0 == key).map_or(MODES[0].1, |m| m.1);
                                let against = page.against.as_ref().map(|(model, level)| {
                                    let model = model.as_deref().map(super::catalog::model_label);
                                    (model.unwrap_or_else(|| "Default model".to_owned()), level.as_deref().map(super::catalog::level_name))
                                });
                                let mut shape = super::composer::shape(ui, [mode, &model, level.as_deref().unwrap_or_default()], false);
                                if let Some((other, l)) = &against {
                                    let both = [&model, other].map(|m| format!("{m}  "));
                                    let levels = format!("{}{}", level.as_deref().unwrap_or_default(), l.as_deref().unwrap_or_default());
                                    shape = super::composer::shape(ui, [mode, &both.join("        "), &levels], false).halved();
                                }
                                let (files, folder) =
                                    super::composer::plus_menu(ui, page.folder.as_deref(), new_line, &mut page.preparing, |_| {});
                                page.attach(files.into_iter().chain(folder));
                                let button = super::composer::mode_button(ui, mode, shape);
                                menu::under(ui, button, |ui| page.mode = super::status_bar::mode_rows(ui, key).or(page.mode));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let missing = page.not_comparable();
                                    let ready =
                                        page.folder.is_some() && page.making.is_none() && missing.is_none() && !page.preparing.talking();
                                    let hint = if page.making.is_some() {
                                        "Making the worktree".to_owned()
                                    } else if page.preparing.talking() {
                                        "Click the microphone to end the dictation first".to_owned()
                                    } else if ready {
                                        format!("Start ({send_key})")
                                    } else if let (Some(missing), true) = (missing, page.folder.is_some()) {
                                        missing.to_owned()
                                    } else if page.downloading.is_some() {
                                        "The project is on its way".to_owned()
                                    } else {
                                        "Choose a folder first".to_owned()
                                    };
                                    let now = if ready { super::composer::Slot::Send } else { super::composer::Slot::Idle };
                                    start |= (super::composer::slot(ui, now, &hint) || enter) && ready;
                                    super::composer::mic_button(ui, &mut page.preparing);
                                    // shortcut: words only; pictures, files and copies would have to be kept until then.
                                    let not = if page.text.trim().is_empty() {
                                        Some("Do it later: write something first")
                                    } else if page.folder.is_none() {
                                        Some("Do it later: choose a folder first")
                                    } else if page.against.is_some() {
                                        Some("Do it later: not while comparing")
                                    } else if page.has_additions() || page.worktree.is_some() {
                                        Some("Only words can wait: take out the files or the copy")
                                    } else {
                                        None
                                    };
                                    let task = || pier::schedule::Task {
                                        text: page.text.trim().to_owned(),
                                        folder: page.folder.clone().unwrap_or_default(),
                                        model: page.model.clone(),
                                        thinking: page.thinking.clone(),
                                        preset: page.preset.clone(),
                                        mode: page.mode.map(str::to_owned),
                                        ..Default::default()
                                    };
                                    if shape.clock && super::schedule_view::clock(ui, not, &mut self.schedule, task).is_some() {
                                        page.text.clear();
                                    }
                                    ui.add_space(4.0);
                                    if let (Some((name, l)), Some(to)) = (&against, &mut page.against) {
                                        let button = super::composer::model_button(ui, name, l.as_deref(), shape);
                                        let id = egui::Id::NULL.with("new_model against");
                                        let (picked, thinking) =
                                            super::catalog::model_and_thinking(ui, button, to.0.as_deref(), to.1.as_deref(), id, |_| {});
                                        to.0 = picked.unwrap_or(to.0.take());
                                        to.1 = thinking.unwrap_or(to.1.take());
                                        ui.label(RichText::new("or").small().weak());
                                    }
                                    let button = super::composer::model_button(ui, &model, level.as_deref(), shape);
                                    let id = egui::Id::NULL.with("new_model");
                                    if button.clicked() {
                                        self.presets = pier::presets::load(&pier::presets::path());
                                    }
                                    let mut preset = None;
                                    let (model, thinking) = (page.model.as_deref(), page.thinking.as_deref());
                                    let (picked, thinking) = super::catalog::model_and_thinking(ui, button, model, thinking, id, |ui| {
                                        preset = super::presets_items(ui, &self.presets, page.preset.as_ref());
                                        menu::separator(ui);
                                    });
                                    page.model = picked.unwrap_or(page.model.take());
                                    page.thinking = thinking.unwrap_or(page.thinking.take());
                                    match preset {
                                        Some(Ok(p)) => page.use_preset(p),
                                        Some(Err(e)) => page.problem = Some(e),
                                        None => {}
                                    }
                                });
                            });
                        });
                        cancel |= can_cancel && escaped;
                        ui.add_space(8.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if page.against.is_some() {
                            ui.label(RichText::new(compare_words(ui.ctx(), page)).small().weak());
                        // Only while nothing is written.
                        } else if page.text.is_empty() {
                            // One alone: "Go on with" offers it in its folder.
                            let mut again = false;
                            if last_time > 1 {
                                let icon = |ui: &egui::Ui, spot| style::paint_icon(ui, icons::MESSAGE_SQUARE, spot, 14.0, t.dim);
                                again = suggestion(ui, icon, &format!("Open the {last_time} conversations from last time"), "").clicked();
                            }
                            // Above the suggestions: these come a moment later, and would push it from under the pointer.
                            if let Some((count, when)) = super::schedule_view::coming(&self.schedule) {
                                let icon = |ui: &egui::Ui, spot| style::paint_icon(ui, icons::CLOCK, spot, 14.0, t.dim);
                                let words = pier::text::count(count, "scheduled request");
                                if suggestion(ui, icon, &words, &format!("next {when}")).clicked() {
                                    super::settings_page::open_at(ui.ctx(), "scheduled");
                                }
                            }
                            act = suggestions(ui, page.folder.as_deref(), &folders, last);
                            if again {
                                act = Some(Act::OpenLastTime);
                            }
                        }
                        ui.add_space(24.0);
                    });
                });
            });
            style::fade_scrolled(ui, mark, &area, 40.0);
        });
        match act {
            Some(Act::OpenLastTime) => {
                for (folder, file) in std::mem::take(&mut self.ws.last_time) {
                    self.ws.open(&folder, Launch::Resume(&file), waker(ui.ctx()));
                }
                self.leave_new_page();
                return;
            }
            Some(Act::Work(folder)) => page.folder = Some(folder),
            Some(Act::OpenFolder) => page.folder = pick_folder().or(page.folder.take()),
            Some(Act::Write(words)) => {
                page.text = words.to_owned();
                // The caret after it, to go on typing.
                if let Some(id) = edit_id {
                    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                    let end = egui::text::CCursor::new(words.chars().count());
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                    state.store(ui.ctx(), id);
                    ui.memory_mut(|m| m.request_focus(id));
                }
            }
            // Open already: shown, not opened twice.
            Some(Act::GoOn(Last { tab: Some(tab), .. })) => {
                self.ws.active = tab;
                self.leave_new_page();
                return;
            }
            // Its Pi has not let go of it yet: opened now, it would be said to be open in another window.
            Some(Act::GoOn(last)) if std::fs::canonicalize(&last.file).is_ok_and(|f| self.ws.open_files().contains(&f)) => {}
            Some(Act::GoOn(last)) => {
                self.ws.open(&last.folder, Launch::Resume(&last.file), waker(ui.ctx()));
                self.leave_new_page();
                return;
            }
            None => {}
        }
        if cancel {
            self.leave_new_page();
        }
        if start {
            self.start_or_make_worktree(ui.ctx());
        }
    }

    /// Starts what the page describes. In a worktree, that is made first: `start_made` goes on once it is there.
    fn start_or_make_worktree(&mut self, ctx: &egui::Context) {
        let Some(mut page) = self.new_page.take() else { return };
        let (Some(folder), Some(from)) = (page.folder.clone(), page.worktree.clone()) else { return self.start(page, ctx) };
        // Off the window's thread: a large project takes seconds to copy.
        let (tx, rx) = std::sync::mpsc::channel();
        let (what, wake, count) = (page.text.clone(), waker(ctx), 1 + usize::from(page.against.is_some()));
        (page.making, page.problem) = (Some((folder.clone(), rx)), None);
        self.new_page = Some(page);
        std::thread::spawn(move || {
            let _ = tx.send(pier::git::new_worktrees(&pier::git::worktrees_dir(), &folder, &what, &from, count));
            wake();
        });
    }

    /// Opens what `page` describes: a conversation, or two to compare.
    fn start(&mut self, mut page: NewPage, ctx: &egui::Context) {
        let copies = page.twin_folder.is_some();
        let twin = page.twin();
        self.open_page(page, ctx);
        let Some(twin) = twin else { return };
        let first = self.ws.active;
        self.open_page(twin, ctx);
        let ids = [self.ws.tabs[first].id, self.ws.tabs[self.ws.active].id];
        self.ws.active = first;
        self.panes = Some(super::panes::Preset::Columns.build(&ids));
        self.compared.push(super::compare::Pair { ids, copies });
    }

    /// The conversation `page` describes, opened and in front; its message goes once Pi is up.
    pub(super) fn open_page(&mut self, page: NewPage, ctx: &egui::Context) {
        let Some(folder) = page.folder.clone() else { return };
        // The folder on the page is the one: the preset's own was put there, and may have been changed since.
        let preset = page.preset.clone().map(|p| pier::presets::Preset {
            cwd: None,
            model: page.model.clone(),
            thinking: page.thinking.clone(),
            ..p
        });
        let launch = match &preset {
            Some(p) => Launch::Preset(p),
            None => Launch::With { model: page.model.as_deref(), thinking: page.thinking.as_deref() },
        };
        self.ws.open(&folder, launch, waker(ctx));
        let (send, mode) = (!page.blank(), page.mode);
        if let Some(tab) = self.ws.active_tab() {
            page.give(tab);
            tab.send_when_ready = send;
            tab.start_mode = mode.filter(|m| *m != MODES[0].0).map(str::to_owned);
        }
    }

    /// Starts the conversation whose worktree has just been made, the window minimised or the settings over it too.
    /// Its page left since, it does not come in front of what is being read.
    pub(super) fn start_made(&mut self, ctx: &egui::Context) {
        if let Some(page) = self.new_page.take_if(|p| p.made()) {
            self.start(page, ctx);
        }
        if let Some(page) = self.kept_page.take_if(|p| p.made()) {
            let (active, panes) = (self.ws.active, self.panes.clone());
            self.start(page, ctx);
            (self.ws.active, self.panes) = (active, panes);
        }
    }

    /// Shows the New conversation page, with what was written there and not sent. `folder`: the project it is asked for
    /// from; `None`: the active one, unless a message being written already has its own.
    pub(super) fn open_new_page(&mut self, folder: Option<PathBuf>) {
        let mut page = self.new_page.take().or(self.kept_page.take()).unwrap_or_default();
        if folder.is_some() || page.blank() {
            page.folder = folder.or_else(|| self.ws.active_project());
        }
        self.new_page = Some(page);
    }

    /// Hides the page. What was written there is kept for the next time it opens.
    pub(super) fn leave_new_page(&mut self) {
        if let Some(page) = self.new_page.take().filter(|p| !p.blank()) {
            self.kept_page = Some(page);
        }
    }

    /// What is written on the page and not sent, kept for the next time Pier starts; else the first message of a
    /// conversation Pi has no file for yet, which nothing else would bring back.
    pub(super) fn keep_page(&mut self) {
        let page = self.new_page.iter().chain(&self.kept_page).map(|p| (p.folder.as_deref(), p.text.as_str().into()));
        let started = self.ws.tabs.iter().filter(|t| t.canonical_file().is_none()).map(|t| (Some(t.folder.as_path()), t.unsent()));
        let (folder, text) = page.chain(started).find(|(_, text)| !text.trim().is_empty()).unwrap_or_default();
        self.ws.left.set_page(folder, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::NewPage;
    use pier::presets::Preset;

    #[test]
    fn a_copy_once_made_starts_with_its_own_files_whatever_the_page_shows_since() {
        let root = std::env::temp_dir().join(format!("pier-made-{}", std::process::id()));
        let (from, copy) = (root.join("blog"), root.join("copy"));
        for folder in [&from, &copy] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("a.md"), "").unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let mut page = NewPage {
            folder: Some("C:/work/api".into()), // chosen while the copy was being made
            attached: vec![pier::attach::Attached::whole(&from.join("a.md"), false)],
            worktree: Some("main".into()),
            making: Some((from, rx)),
            ..Default::default()
        };
        assert!(!page.made(), "still on its way");
        tx.send(Ok(vec![copy.clone()])).unwrap();
        assert!(page.made());
        assert_eq!((page.folder.as_deref(), page.worktree.as_ref()), (Some(copy.as_path()), None));
        assert_eq!(page.attached[0].within(&copy).name, "a.md");
        assert!(!page.made(), "once");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn two_models_get_the_same_request_each_in_its_copy_or_both_only_read() {
        let other = Some((Some("p/small".to_owned()), None));
        let page = || NewPage { folder: Some("C:/one".into()), text: "Fix it".into(), against: other.clone(), ..Default::default() };
        let mut copies = NewPage { twin_folder: Some("C:/two".into()), ..page() };
        let twin = copies.twin().unwrap();
        assert_eq!((twin.folder, twin.text.as_str(), twin.model.as_deref()), (Some("C:/two".into()), "Fix it", Some("p/small")));
        assert_eq!((copies.mode, twin.mode), (None, None));
        let mut one = page();
        let twin = one.twin().unwrap();
        assert_eq!((twin.folder, twin.mode, one.mode), (Some("C:/one".into()), Some("plan"), Some("plan")), "one folder: neither writes");
        assert!(one.twin().is_none(), "once");

        assert_eq!(page().not_comparable(), Some("Reading the folder"), "never two in a folder that may be written to");
        assert!(NewPage { worktree: Some("main".into()), ..page() }.not_comparable().is_none());
        assert!(NewPage { model: Some("p/small".into()), mode: Some("plan"), ..page() }.not_comparable().is_some(), "twice the same");
    }

    #[test]
    fn a_project_downloaded_is_the_folder_unless_another_was_chosen_since() {
        let ended = |chosen: Option<&str>, how: Result<std::path::PathBuf, String>| {
            let (tx, rx) = std::sync::mpsc::channel();
            let mut page =
                NewPage { folder: chosen.map(std::path::PathBuf::from), downloading: Some(("blog".into(), rx)), ..Default::default() };
            page.downloaded();
            assert!(page.downloading.is_some() && page.has_additions(), "on its way");
            tx.send(how).unwrap();
            page.downloaded();
            assert!(page.downloading.is_none());
            (page.folder, page.problem)
        };
        assert_eq!(ended(None, Ok("C:/blog".into())), (Some("C:/blog".into()), None));
        assert_eq!(ended(Some("C:/api"), Ok("C:/blog".into())), (Some("C:/api".into()), None));
        assert_eq!(ended(None, Err("no such project".into())), (None, Some("no such project".into())));
    }

    #[test]
    fn a_preset_sets_the_page_and_a_second_click_takes_it_back() {
        let review = Preset {
            name: "Review".into(),
            cwd: Some("C:/work/api".into()),
            model: None,
            thinking: Some("high".into()),
            tools: Some("read".into()),
            append_system_prompt: None,
        };
        let mut page = NewPage { folder: Some("C:/work/blog".into()), model: Some("a/b".into()), ..Default::default() };
        page.use_preset(Preset { cwd: None, ..review.clone() });
        assert_eq!(page.folder, Some("C:/work/blog".into()), "no folder of its own: the page's stays");
        page.use_preset(review.clone());
        assert_eq!((page.model.as_deref(), page.thinking.as_deref()), (None, Some("high")));
        assert_eq!(page.folder, Some("C:/work/api".into()));
        page.use_preset(review);
        assert_eq!((page.preset, page.thinking), (None, None));
    }
}
