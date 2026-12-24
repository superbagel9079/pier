//! The egui window: draws the workspace (tabs, start screen, menus) and asks the user. No session logic here:
//! that lives in `pier::workspace`, so the interface can be reworked without touching what Pier does.

mod accounts_page;
mod addons_page;
mod agents_view;
mod approvals;
mod browser;
mod catalog;
mod composer;
mod diagnostics_page;
mod diff_view;
#[cfg(windows)]
pub mod dwrite;
mod files_view;
mod git_view;
mod health_page;
mod icons;
mod info;
mod markdown;
mod menu;
mod motion;
mod new_page;
mod notify;
mod palette;
mod panes;
mod picture;
#[cfg(test)]
mod preview;
mod projects_page;
mod queue_view;
mod review;
mod search;
mod settings_page;
mod sidebar;
mod status_bar;
pub mod style;
mod transcript_view;
mod updates_page;
mod viewer;
pub mod window;

use eframe::egui;
use pier::awake::KeepAwake;
use pier::presets::{self, Preset};
use pier::recent;
use pier::session::state::Attention;
use pier::settings::Settings;
use pier::workspace::{Launch, Workspace};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use style::Tip;

/// Opens a file with the system's default app for its type.
fn open_in_editor(path: &Path) -> std::io::Result<()> {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener).arg(path).spawn().map(drop)
}

// shortcut: blocks the window while open (approval deadlines still run), move to a thread if that bothers.
fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().set_title("Choose the project folder").pick_folder()
}

/// The tab whose × asks to stop a run: kept in egui's memory until answered.
fn closing_id() -> egui::Id {
    egui::Id::NULL.with("close_confirm")
}

impl PierApp {
    /// A tab's ×: closes it at once if Pi is idle (it stays in the folder's list, to resume); while Pi works or
    /// waits for an approval, asks first.
    fn close_tab(&mut self, ctx: &egui::Context, i: usize) {
        let Some(tab) = self.ws.tabs.get(i) else { return };
        if tab.busy() {
            ctx.data_mut(|d| d.insert_temp(closing_id(), tab.id));
        } else {
            self.ws.close(i);
        }
    }

    /// The question for a busy tab's ×: Stop and close, or Keep it.
    fn close_confirm(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(id) = ctx.data(|d| d.get_temp::<u64>(closing_id())) else { return };
        let Some(i) = self.ws.tabs.iter().position(|t| t.id == id) else {
            ctx.data_mut(|d| d.remove::<u64>(closing_id()));
            return;
        };
        let t = style::theme(ui);
        let title = self.ws.tabs[i].title();
        let frame =
            egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(style::radius(ui)).inner_margin(20);
        let mut answer = None;
        let modal = egui::Modal::new(closing_id()).frame(frame).show(&ctx, |ui| {
            ui.set_width(380.0);
            ui.label(style::strong(format!("Stop \"{title}\"?")));
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Pi is still working on it. Closing stops the run; the conversation stays in the folder's list, to pick up later.",
                )
                .weak(),
            );
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(style::primary(ui, "Stop and close")).clicked() {
                    answer = Some(true);
                }
                if ui.button("Keep it").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(close) = answer {
            ctx.data_mut(|d| d.remove::<u64>(closing_id()));
            if close {
                self.ws.close(i);
            }
        }
    }
}

/// What a preset sets, in a line: model, thinking, tools, its own prompt, its folder.
fn preset_summary(p: &Preset) -> String {
    let mut parts = Vec::new();
    if let Some(m) = &p.model {
        parts.push(m.rsplit('/').next().unwrap_or(m).to_owned());
    }
    if let Some(t) = &p.thinking {
        parts.push(format!("thinking {t}"));
    }
    if let Some(t) = &p.tools {
        parts.push(t.replace(',', " · "));
    }
    if p.append_system_prompt.is_some() {
        parts.push("own prompt".to_owned());
    }
    if let Some(dir) = &p.cwd {
        parts.push(dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned()));
    }
    parts.join("  ·  ")
}

/// Repaints the window when a tab's Pi sends something.
fn waker(ctx: &egui::Context) -> impl Fn() + Send + Clone + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// Windows paints a newly exposed area of the window (while it is being resized, before Pier draws) with the window
/// class brush; winit sets none, so it showed black. Same color as Pier's panels, so the gap does not show.
/// `None`, a see-through window: black, which Windows shows as transparent there. Its surface is painted at once:
/// left as Windows made it, it lay as a light grey rectangle (the window's first size) over the material.
#[cfg(windows)]
fn window_background(frame: &eframe::Frame, color: Option<egui::Color32>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Gdi::{
        BLACK_BRUSH, CreateSolidBrush, GetStockObject, RDW_ERASE, RDW_ERASENOW, RDW_INVALIDATE, RedrawWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW};
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(w) = handle.as_raw() else { return };
    let hwnd = w.hwnd.get() as _;
    // SAFETY: plain Win32 calls on Pier's own live window; the brush lives as long as the window class (a stock one
    // always).
    unsafe {
        let brush = match color {
            // COLORREF is 0x00BBGGRR.
            Some(c) => CreateSolidBrush(u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16),
            None => GetStockObject(BLACK_BRUSH),
        };
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush as isize);
        if color.is_none() {
            RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
        }
    }
}

#[cfg(not(windows))]
fn window_background(_frame: &eframe::Frame, _color: Option<egui::Color32>) {}

/// The folder's last component, or the whole path for a drive root.
fn folder_name(folder: &Path) -> String {
    if pier::recent::is_no_folder(folder) {
        return "No folder".to_owned();
    }
    if let Some(name) = pier::projects::look_of(folder).and_then(|l| l.name) {
        return name;
    }
    folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.display().to_string())
}

/// The tab a key goes to among `count` (at least one): Ctrl+1…8 (`number` 0 to 7) that one or the last there is,
/// Ctrl+9 (8) the last, otherwise the next or, `back`, the previous, round the ends.
fn tab_after(active: usize, count: usize, number: Option<usize>, back: bool) -> usize {
    let at = active.min(count - 1);
    match number {
        Some(8) => count - 1,
        Some(n) => n.min(count - 1),
        None if back => (at + count - 1) % count,
        None => (at + 1) % count,
    }
}

/// "5 min ago" style age, coarse on purpose.
fn ago(secs: u64) -> String {
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86_400),
    }
}

pub struct PierApp {
    ws: Workspace,
    history: sidebar::History,
    /// Narrow window: the left column shows only when asked.
    sidebar_open: bool,
    /// The New conversation page, shown in the middle column instead of the active tab.
    new_page: Option<new_page::NewPage>,
    /// presets.json, read when the Presets menu opens; an error is shown, not hidden.
    presets: Result<Vec<Preset>, String>,
    /// Window title last sent, so it is only re-sent when it changes.
    title: String,
    /// Holds off system sleep while a run is going.
    awake: KeepAwake,
    /// Set once Windows refused the hold: reported once, not retried every frame.
    awake_failed: bool,
    /// The window's own background is set once, on the first frame (and again when the theme changes).
    background_set: bool,
    settings: Settings,
    /// The settings file could not be read or saved; shown on the Settings page.
    settings_error: Option<String>,
    /// The settings as last written, while they have changed since.
    settings_unsaved: Option<Settings>,
    /// The same after a write that failed: the next change writes those too.
    settings_failed: Option<Settings>,
    /// The Settings page replaces the middle column while open.
    settings_open: bool,
    /// The window was made see-through when it opened (a material other than Solid, with DirectX 12).
    see_through: bool,
    /// Windows notifications, from Pier's window (known from the first frame).
    notifier: notify::Notifier,
    /// A project file open over the conversation (from the Files view or a changed file), and whether it shows: a
    /// file closed with unsaved edits is kept, to come back to.
    files: Vec<files_view::FilePage>,
    /// The file tab shown (an index in `files`), in place of the conversation.
    file_shown: Option<usize>,
    /// A file tab whose × waits on Save / Don't save / Cancel.
    closing_file: Option<usize>,
    /// Pier asked to close with files edited and not saved: the question is up (`quit_ask`), or answered (`quitting`).
    quit_ask: bool,
    quitting: bool,
    /// The conversation the file was opened from: going to another one shows that one.
    file_tab: Option<u64>,
    /// The conversation whose Changes page shows in the middle, in place of the conversation.
    review: Option<u64>,
    /// The conversations shown beside and above one another (None: the active one alone).
    panes: Option<panes::Node>,
    /// The active conversation as the panes last saw it: one chosen from the tabs takes its pane.
    pane_focus: u64,
    /// A conversation taken by the pointer, from its tab or its pane, on its way to a pane.
    lift: Option<panes::Lift>,
    /// The browser tabs, each shown in a pane beside a conversation.
    browsers: browser::Browsers,
}

impl PierApp {
    pub fn new(pi_args: Vec<String>, settings: Settings, settings_error: Option<String>, see_through: bool) -> Self {
        window::set_opened_see_through(see_through);
        let kept = Duration::from_secs(settings.restore_points_days.max(1).saturating_mul(24 * 3600));
        // Pier's browser for Pi: its address known before any Pi starts, its server among Pi's.
        if let Some(endpoint) = browser::serve() {
            let _ = pier::pi::process::BROWSER.set(endpoint);
        }
        std::thread::spawn(pier::addons::ensure_browser_server);
        // Looking only: the Updates page shows what it found, nothing is installed.
        if !cfg!(test) && pier::updates::due(settings.update_check) {
            pier::updates::check(|| ());
        }
        std::thread::spawn(move || pier::checkpoint::prune(&pier::checkpoint::dir(), kept));
        Self {
            ws: Workspace::new(pi_args, recent::path()),
            history: Default::default(),
            sidebar_open: false,
            new_page: None,
            presets: Ok(vec![]),
            title: String::new(),
            awake: KeepAwake::default(),
            awake_failed: false,
            background_set: false,
            settings,
            settings_error,
            settings_unsaved: None,
            settings_failed: None,
            settings_open: false,
            see_through,
            notifier: Default::default(),
            files: Vec::new(),
            file_shown: None,
            closing_file: None,
            quit_ask: false,
            quitting: false,
            file_tab: None,
            review: None,
            panes: None,
            pane_focus: 0,
            lift: None,
            browsers: browser::Browsers::default(),
        }
    }

    /// A new tab in the active tab's folder, or in a folder the user picks when there is none.
    fn open_here(&mut self, launch: Launch, ctx: &egui::Context) {
        if let Some(folder) = self.ws.active_folder().or_else(pick_folder) {
            self.ws.open(&folder, launch, waker(ctx));
        }
    }

    /// Flashes the taskbar when a tab the user is not looking at needs them, and counts pending approvals in the title.
    fn call_attention(&mut self, ctx: &egui::Context) {
        // While hidden, `focused` keeps its last value: minimized or covered also means "not looking".
        let focused = ctx.input(|i| {
            let v = i.viewport();
            v.focused.unwrap_or(true) && !v.minimized.unwrap_or(false) && !v.occluded.unwrap_or(false)
        });
        let wanted = |why: &Attention| match why {
            Attention::Approval => self.settings.flash_when_approval,
            Attention::RunEnded => self.settings.flash_when_done,
        };
        if let Some((why, i)) = self.ws.attention_from(focused).filter(|(why, _)| wanted(why)) {
            let kind = match why {
                Attention::Approval => egui::UserAttentionType::Critical,
                Attention::RunEnded => egui::UserAttentionType::Informational,
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(kind));
            // And a Windows notification, the window not being looked at: which conversation, and what happened.
            if !focused && let Some(tab) = self.ws.tabs.get(i) {
                let folder = folder_name(&tab.folder);
                let title = format!("Pier · {folder}");
                let what = match why {
                    Attention::Approval => match tab.t.approvals().front() {
                        Some(a) => format!("{}\n{}", approvals::heading(a), tab.title()),
                        None => format!("Pi waits for you\n{}", tab.title()),
                    },
                    Attention::RunEnded => {
                        let how = match tab.t.state() {
                            pier::session::state::State::Failed => "Pi stopped on an error",
                            pier::session::state::State::Crashed => "Pi quit",
                            pier::session::state::State::Stopped => "Run stopped",
                            _ => "Pi is done",
                        };
                        format!("{how}\n{}", tab.title())
                    }
                };
                self.notifier.show(&title, &what);
            }
        }
        let waiting = self.ws.waiting_approvals();
        let title = if waiting == 0 { "Pier".to_owned() } else { format!("Pier · {waiting} waiting for approval") };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// The presets, each with what it sets under its name; one click opens a new conversation launched with one; then Edit presets….
    fn presets_items(&mut self, ui: &mut egui::Ui) {
        let mut pick = None;
        let mut examples = false;
        match &self.presets {
            Err(e) => menu::error(ui, e),
            Ok(list) if list.is_empty() => {
                menu::note(ui, "No presets yet. A preset starts a conversation with its own model, thinking and tools.");
                ui.add_space(2.0);
                examples = menu::Item::new("Create example presets").icon(icons::PLUS).show(ui).clicked();
            }
            Ok(list) => {
                for (i, p) in list.iter().enumerate() {
                    let detail = preset_summary(p);
                    let mut item = menu::Item::new(&p.name).icon(icons::ZAP);
                    if !detail.is_empty() {
                        item = item.detail(&detail);
                    }
                    if item.show(ui).tip(p.args().join(" ")).clicked() {
                        pick = Some(i);
                        ui.close();
                    }
                }
            }
        }
        menu::separator(ui);
        if menu::Item::new("Edit presets…").icon(icons::PENCIL).note("presets.json").show(ui).clicked() {
            if let Err(e) = presets::ensure_file().and_then(|p| open_in_editor(&p)) {
                self.presets = Err(format!("cannot open presets.json: {e}"));
            }
            ui.close();
        }
        // The examples written, the menu stays open on them.
        if examples {
            self.presets = presets::ensure_file().map_err(|e| format!("cannot write presets.json: {e}")).and_then(|p| presets::load(&p));
        }
        if let Some(i) = pick
            && let Ok(list) = &self.presets
        {
            let preset = list[i].clone();
            match preset.cwd.clone() {
                Some(dir) => self.ws.open(&dir, Launch::Preset(&preset), waker(ui.ctx())),
                None => self.open_here(Launch::Preset(&preset), ui.ctx()),
            }
            self.new_page = None;
        }
    }
}

impl eframe::App for PierApp {
    /// Cleared to nothing: Pier paints its own background, and a see-through window must let the material show.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Runs before every frame and also while the window is minimized or covered, when `ui` does not run:
    /// Pi's events, deadlines, taskbar alerts, keep-awake and replies to Pi must not wait for the window.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.see_through {
            window::pace();
        }
        self.hold_close(ctx);
        self.ws.update(Instant::now());
        // The file view's Wrap lines toggle: kept in the settings.
        let wrap = pier::settings::WRAP_FILES.load(std::sync::atomic::Ordering::Relaxed);
        if wrap != self.settings.wrap_files {
            self.settings_changed(self.settings.clone());
            self.settings.wrap_files = wrap;
        }
        if self.ws.any_approval_pending() {
            ctx.request_repaint_after(Duration::from_secs(1)); // countdown and expiry without input
        }
        self.call_attention(ctx);
        if !self.awake_failed
            && let Err(e) = self.awake.set(self.settings.keep_awake && self.ws.any_running())
        {
            self.awake_failed = true;
            if let Some(tab) = self.ws.active_tab() {
                tab.t.error(format!("Could not prevent sleep: {e}"));
            }
        }
        self.ws.flush();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        motion::refresh(ui.ctx(), self.settings.motion);
        if style::tick(ui.ctx(), &self.settings) {
            self.background_set = false; // the theme's change has ended: the window's own background follows it
        }
        if !self.background_set {
            self.background_set = true;
            // A see-through window gets black, transparent there: a colour would show as a solid band while resizing.
            window_background(frame, (!self.see_through).then_some(ui.visuals().panel_fill));
            self.notifier.attach(frame);
            window::frame(frame, ui.visuals().dark_mode, self.see_through.then_some(self.settings.material));
        }
        browser::attach(ui.ctx());
        let started = std::time::Instant::now();
        self.draw(ui);
        frame_meter(ui.ctx(), started.elapsed(), self.settings.frame_meter);
        // Pi asked for the browser: a page beside the conversation, or the one there is, shown.
        if browser::wanted() {
            match self.browsers.pages.first().map(|p| p.id) {
                None if !self.ws.tabs.is_empty() => self.new_browser(ui.ctx(), ""),
                Some(id) => self.show_browser(id),
                None => {}
            }
            ui.ctx().request_repaint();
        }
        // The pages where their panes are, hidden under what Pier shows over them (a page is a window above Pier's).
        let ctx = ui.ctx().clone();
        // Menus and tips are cut out of the page instead (where they are); these cover it whole.
        let covered =
            palette::is_open(&ctx) || viewer::is_open(&ctx) || self.lift.is_some() || self.closing_file.is_some() || self.quit_ask;
        self.browsers.sync(&ctx, frame, covered);
        // After the panels, so a click's answer leaves in the same frame.
        self.ws.flush();
    }
}

/// A frame Pier took long to draw goes to the log. With the Frame meter setting (or `PIER_FRAMES`): what each
/// frame costs, in the window's top right corner; with `PIER_FRAMES`, also one line per frame in
/// `%LOCALAPPDATA%\Pier\frames.csv` (written each second): when, the time Pier took to draw it, the time since the
/// last one, what the wheel gave and what went on. The worst of the last second leaves out the first frame after a
/// pause (its gap is the pause).
fn frame_meter(ctx: &egui::Context, drew: std::time::Duration, shown: bool) {
    use std::io::Write;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    // Longer than three frames at 60 Hz: a hitch anyone sees.
    if drew > Duration::from_millis(50) {
        pier::diag::info(pier::diag::Source::Frames, format!("slow frame: drawn in {:.0} ms", drew.as_secs_f32() * 1000.0));
    }
    health_page::record_frame(drew.as_secs_f32() * 1000.0, ctx.input(|i| i.unstable_dt) * 1000.0);
    let csv = *ON.get_or_init(|| std::env::var_os("PIER_FRAMES").is_some());
    if !shown && !csv {
        return;
    }
    let id = egui::Id::NULL.with("frame meter");
    let (now, gap) = ctx.input(|i| (i.time, i.unstable_dt));
    let (given, out): (f32, f32) = ctx.data(|d| d.get_temp(egui::Id::NULL.with("wheel seen"))).unwrap_or_default();
    let mut seen: Vec<(f64, f32, f32)> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let cpu = drew.as_secs_f32() * 1000.0;
    let gap = gap * 1000.0;
    seen.push((now, cpu, gap));
    seen.retain(|(t, ..)| now - t < 1.0);
    let worst_gap = seen.iter().map(|s| s.2).filter(|g| *g < 250.0).fold(0.0, f32::max);
    let worst_cpu = seen.iter().map(|s| s.1).fold(0.0, f32::max);
    let text =
        format!("draw {cpu:4.1} ms (worst {worst_cpu:4.1})  ·  gap {gap:5.1} ms (worst {worst_gap:5.1})  ·  {} frames/s", seen.len());
    ctx.data_mut(|d| d.insert_temp(id, seen));
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if csv {
        log.push(format!("{now:.4},{cpu:.2},{gap:.2},{given:.1},{out:.1}"));
    }
    if log.len() >= 120 {
        let path = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pier");
        let _ = std::fs::create_dir_all(&path);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path.join("frames.csv")) {
            let _ = writeln!(f, "{}", log.join("\n"));
        }
        log.clear();
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, id));
    let galley = painter.layout_no_wrap(text, egui::FontId::monospace(12.0), egui::Color32::WHITE);
    let at = ctx.content_rect().right_top() + egui::vec2(-galley.size().x - 160.0, 8.0);
    let rect = egui::Rect::from_min_size(at, galley.size()).expand(5.0);
    painter.rect_filled(rect, 4, egui::Color32::from_black_alpha(220));
    painter.galley(at, galley, egui::Color32::WHITE);
}

impl PierApp {
    /// pier-interface's window: the rail of icons, the conversations by folder, the conversation (or the New
    /// conversation page) under its head and tabs, and what waits for the user on the right. Settings take the whole
    /// window, as there.
    fn draw(&mut self, ui: &mut egui::Ui) {
        motion::ease_wheel(ui.ctx());
        // First: an open picture takes the wheel and Escape before the shortcuts and the conversation would.
        viewer::show(ui.ctx());
        let backdrop = style::backdrop(ui);
        let window = ui.ctx().content_rect();
        window::drag_area(ui);
        self.shortcuts(ui);
        self.palette(ui);
        self.close_confirm(ui);
        self.quit_confirm(ui);
        // A menu asked for a settings page (the model menu, for Models).
        if ui.data_mut(|d| d.remove_temp::<bool>(settings_page::open_id())).unwrap_or(false) {
            self.settings_open = true;
        }
        self.keep_settings(ui.ctx());
        if self.settings_open {
            self.settings_page(ui);
            style::remember_keys(ui.ctx());
            style::paint_background(ui, backdrop, &self.settings, window, self.see_through);
            window::controls(ui);
            return;
        }
        let width = ui.available_width();
        let narrow = width < sidebar::MIN_WINDOW;
        // Wide: shown unless hidden from the rail; narrow: only when asked for.
        let sidebar_shown = narrow == self.sidebar_open;
        self.load_saved(ui.ctx());
        self.rail(ui, sidebar_shown);
        if sidebar_shown {
            self.sidebar(ui);
        }
        // A sign-in starts (Pi asked, the user allowed): the right column opens once, where its code shows.
        if let Some(s) = pier::forge::sign_in_state().filter(pier::forge::SignIn::running) {
            let id = egui::Id::NULL.with(("sign-in revealed", s.started));
            if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
                ui.data_mut(|d| d.insert_temp(id, true));
                info::reveal(ui);
            }
        }
        // Folded away while it would only say there is nothing to show: no conversation, nothing waiting.
        let info_shown = self.info_has_content() && info::shown(ui, ui.ctx().content_rect().width() >= info::MIN_WINDOW);
        if info_shown {
            let current = self.file_shown.map(|i| self.files[i].path.clone());
            info::show(&mut self.ws, ui, self.new_page.is_some(), current.as_deref());
        }
        self.take_file_request(ui);
        if let Some(id) = review::take_request(ui.ctx()) {
            self.review = Some(id);
            self.new_page = None;
            self.file_shown = None;
            if let Some(i) = self.ws.tabs.iter().position(|t| t.id == id) {
                self.ws.active = i;
            }
        }
        // Its conversation closed, or another one chosen: the Changes page goes.
        if self.review.is_some()
            && (self.new_page.is_some() || self.file_shown.is_some() || self.ws.active_tab().map(|t| t.id) != self.review)
        {
            self.review = None;
        }
        // The Git view's "Open as a project": the New conversation page, in that folder.
        if let Some(folder) = git_view::take_open(ui.ctx()) {
            self.new_page = Some(new_page::NewPage { folder: Some(folder), ..Default::default() });
        }
        // "Go to the conversation" in the right column.
        if let Some(i) = info::take_go(ui.ctx()).and_then(|id| self.ws.tabs.iter().position(|t| t.id == id)) {
            self.show_tab(i);
        }
        // Another conversation chosen (the sidebar, a shortcut): it shows, not the file.
        if self.file_shown.is_some() && self.ws.active_tab().map(|t| t.id) != self.file_tab {
            self.file_shown = None;
        }
        self.close_file_confirm(ui);
        self.head(ui, info_shown);
        // What the panels left: the conversation, lit alone when the gradient does not go around the window.
        let lit = if self.settings.gradient_around { window } else { ui.available_rect_before_wrap() };
        style::paint_background(ui, backdrop, &self.settings, lit, self.see_through);
        let new_page = self.new_page.is_some() || (self.ws.tabs.is_empty() && self.file_shown.is_none());
        if new_page {
            self.new_page(ui);
        } else if let Some(i) = self.file_shown {
            // An approval still shows over the file: Pi waits on it either way.
            let page = &mut self.files[i];
            let diffs = match self.ws.tabs.get_mut(self.ws.active) {
                Some(tab) => {
                    approvals::show(tab, ui, true);
                    if page.folder == tab.folder { files_view::pi_diffs(tab.t.entries(), &tab.folder, &page.path) } else { Vec::new() }
                }
                None => Vec::new(),
            };
            if files_view::show(page, ui, &diffs, true) {
                self.file_shown = None;
            }
        } else if let Some(tab) = self.review.and_then(|id| self.ws.tabs.iter_mut().find(|t| t.id == id)) {
            if review::page(tab, ui) {
                self.review = None;
            }
        } else if !self.ws.tabs.is_empty() {
            self.show_panes(ui);
        }
        self.drive_lift(ui.ctx());
        window::controls(ui);
        files_view::drop_pictures(ui.ctx(), &self.files);
        style::remember_keys(ui.ctx());
    }

    /// Conversation `i`, in front of whatever covered it.
    fn show_tab(&mut self, i: usize) {
        self.ws.active = i;
        self.new_page = None;
        self.file_shown = None;
        self.review = None;
        self.settings_open = false;
    }

    /// Writes changed settings, once the pointer is up: a colour or a slider dragged changes them at every frame.
    fn keep_settings(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if let Some(before) = self.settings_unsaved.take()
            && !cfg!(test)
        {
            self.settings_error = pier::settings::save_changes(&pier::settings::path(), &before, &self.settings).err();
            if self.settings_error.is_some() {
                self.settings_failed = Some(before);
            }
        }
    }

    /// The settings are no longer as `before`: `keep_settings` writes them.
    fn settings_changed(&mut self, before: Settings) {
        let failed = self.settings_failed.take();
        self.settings_unsaved.get_or_insert_with(|| failed.unwrap_or(before));
    }

    /// The files and instructions edited and not saved, by name.
    fn unsaved(&self, ctx: &egui::Context) -> Vec<String> {
        let files = self.files.iter().filter(|f| f.dirty()).map(|f| f.name());
        files.chain(projects_page::unsaved(ctx)).collect()
    }

    /// Closing Pier with something not saved is held back, and asked about. Before anything is drawn: a minimised window
    /// closes without being drawn again, so it is brought back.
    fn hold_close(&mut self, ctx: &egui::Context) {
        if self.quitting || !ctx.input(|i| i.viewport().close_requested()) || self.unsaved(ctx).is_empty() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if ctx.input(|i| i.viewport().minimized) == Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.quit_ask = true;
    }

    /// One conversation in `ui`: the queue, the composer, an approval, the transcript. `active`: of those side by side,
    /// the one the keys and what is pasted are for.
    fn conversation(tab: &mut pier::workspace::Tab, ui: &mut egui::Ui, settings: &Settings, active: bool) {
        let conversation = ui.available_rect_before_wrap();
        // Working, not waiting on you: the pointer says so over the conversation (everything still answers).
        let working = tab.t.state() == pier::session::state::State::Running;
        queue_view::show(tab, ui);
        composer::show(tab, ui, settings.send_with_ctrl_enter, active);
        review::summary(tab, ui);
        approvals::show(tab, ui, active);
        markdown::set_root(ui.ctx(), Some(tab.folder.clone()));
        transcript_view::show(tab, ui, settings.fold_runs);
        markdown::set_root(ui.ctx(), None);
        search::drawn(ui.ctx());
        if working && ui.rect_contains_pointer(conversation) && ui.ctx().output(|o| o.cursor_icon) == egui::CursorIcon::Default {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Progress);
        }
    }

    /// A file asked for (the Files view, a changed file): its own tab, the one it has if it is open already.
    fn take_file_request(&mut self, ui: &egui::Ui) {
        let Some((path, mode)) = files_view::take_request(ui.ctx()) else { return };
        let Some(folder) = self.ws.active_folder() else { return };
        // A path Pi wrote can leave the project (`..`, absolute, a link): Pier does not open or save those.
        if !files_view::inside(&folder, &path) {
            return;
        }
        let i = match self.files.iter().position(|f| files_view::same_file(&f.path, &path)) {
            Some(i) => {
                self.files[i].set_mode(mode);
                i
            }
            None => {
                self.files.push(files_view::FilePage::open(path, folder, mode));
                self.files.len() - 1
            }
        };
        self.show_file(i);
    }

    /// Shows file tab `i` in place of the conversation.
    pub(super) fn show_file(&mut self, i: usize) {
        self.new_page = None;
        self.file_shown = Some(i);
        self.file_tab = self.ws.active_tab().map(|t| t.id);
    }

    /// Takes a project out of Pier's lists (its files and Pi's conversations stay): the sidebar, the projects, and the
    /// New conversation page, which goes to the next project rather than keep the one removed.
    pub(super) fn remove_project(&mut self, folder: &std::path::Path) {
        self.ws.forget_folder(folder);
        if let Some(projects) = self.history.projects.as_mut() {
            projects.forget(folder);
        }
        if let Some(page) = self.new_page.as_mut()
            && page.folder.as_deref().is_some_and(|f| pier::recent::same(f, folder))
        {
            page.folder = self.ws.recent.first().cloned();
        }
    }

    /// Closes file tab `i`; with unsaved edits, asks first.
    pub(super) fn close_file(&mut self, i: usize, ask: bool) {
        if ask && self.files[i].dirty() {
            self.closing_file = Some(i);
            return;
        }
        self.files.remove(i);
        let after = |at: Option<usize>| match at {
            Some(j) if j == i => None,
            Some(j) if j > i => Some(j - 1),
            other => other,
        };
        // The file shown closed: its neighbour in the strip shows, the one on its right, else on its left, as a
        // browser does; the conversation only once no file is left.
        let was_shown = self.file_shown == Some(i);
        self.file_shown = after(self.file_shown);
        if was_shown && !self.files.is_empty() {
            self.file_shown = Some(i.min(self.files.len() - 1));
        }
        self.closing_file = after(self.closing_file);
    }

    /// Closing Pier (its ×, Alt+F4, the taskbar) with files edited and not saved: held back, and asked about.
    fn quit_confirm(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.quit_ask {
            return;
        }
        let edited = self.unsaved(&ctx);
        if edited.is_empty() {
            self.quit_ask = false;
            return;
        }
        let why_id = egui::Id::NULL.with("quit not saved");
        let t = style::theme(ui);
        let frame =
            egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(style::radius(ui)).inner_margin(20);
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::NULL.with("quit_unsaved")).frame(frame).show(&ctx, |ui| {
            ui.set_width(400.0);
            let what = if edited.len() == 1 { format!("\"{}\"", edited[0]) } else { format!("{} files", edited.len()) };
            ui.label(style::strong(format!("Save the changes to {what} before closing Pier?")));
            ui.add_space(6.0);
            if edited.len() > 1 {
                ui.label(egui::RichText::new(edited.join(", ")).weak());
            }
            ui.label(egui::RichText::new("Not saved, they are lost when Pier closes.").weak());
            if let Some(why) = ui.data(|d| d.get_temp::<String>(why_id)) {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(why).color(t.red));
            }
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(style::primary(ui, "Save all")).clicked() {
                    answer = Some(Some(true));
                }
                if ui.button("Don't save").clicked() {
                    answer = Some(Some(false));
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(None);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(None);
        }
        if answer.is_some() {
            ctx.data_mut(|d| d.remove::<String>(why_id));
        }
        match answer {
            Some(Some(save)) => {
                self.quit_ask = false;
                if save {
                    let now = ctx.input(|i| i.time);
                    // A file that cannot be saved (changed on disk, an error) keeps Pier open, on that file.
                    if let Some(i) = (0..self.files.len()).find(|&i| self.files[i].dirty() && !self.files[i].save_now(now)) {
                        self.show_file(i);
                        self.settings_open = false;
                        return;
                    }
                    if let Err(why) = projects_page::save_all(&ctx, now) {
                        ctx.data_mut(|d| d.insert_temp(why_id, why));
                        self.quit_ask = true;
                        return;
                    }
                }
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(None) => self.quit_ask = false,
            None => {}
        }
    }

    /// The question for an edited file's ×: Save, Don't save, or Cancel.
    fn close_file_confirm(&mut self, ui: &egui::Ui) {
        let Some(i) = self.closing_file.filter(|&i| i < self.files.len()) else {
            self.closing_file = None;
            return;
        };
        let ctx = ui.ctx().clone();
        let t = style::theme(ui);
        let name = self.files[i].name();
        let frame =
            egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(style::radius(ui)).inner_margin(20);
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::NULL.with("closing_file")).frame(frame).show(&ctx, |ui| {
            ui.set_width(380.0);
            ui.label(style::strong(format!("Save the changes to \"{name}\"?")));
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Not saved, they are lost when the tab closes.").weak());
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(style::primary(ui, "Save")).clicked() {
                    answer = Some(Some(true));
                }
                if ui.button("Don't save").clicked() {
                    answer = Some(Some(false));
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(None);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(None);
        }
        match answer {
            Some(Some(save)) => {
                self.closing_file = None;
                // Saved first; a save that fails (or finds the file changed on disk) keeps the tab, to say why.
                if save && !self.files[i].save_now(ctx.input(|i| i.time)) {
                    self.show_file(i);
                    return;
                }
                self.close_file(i, false);
            }
            Some(None) => self.closing_file = None,
            None => {}
        }
    }

    /// The right column has something to show: a conversation's details, or an approval waiting.
    fn info_has_content(&self) -> bool {
        (self.new_page.is_none() && !self.ws.tabs.is_empty())
            || self.ws.any_approval_pending()
            || pier::forge::sign_in_state().is_some_and(|s| s.running())
    }

    /// Pier's keys, taken before any widget sees them: Ctrl+T new conversation, Ctrl+W closes the tab (not while it
    /// works or waits for you), Ctrl+Tab / Ctrl+Shift+Tab next / previous tab, Ctrl+1…8 a tab and Ctrl+9 the last,
    /// Ctrl+, the settings, Escape stops the run. The approval card's keys are in approvals.rs.
    fn shortcuts(&mut self, ui: &mut egui::Ui) {
        use egui::{Key, Modifiers};
        let ctx = ui.ctx().clone();
        let (settings, new, close, cycle, back, number) = ctx.input_mut(|i| {
            let shift = i.modifiers.shift;
            let cycle = i.consume_key(Modifiers::COMMAND, Key::Tab);
            // Ctrl+digit by the key's place too: on AZERTY the digits need Shift, the keys are where they are.
            const DIGITS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            let mut number = None;
            i.events.retain(|e| match e {
                egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } if modifiers.command && !modifiers.alt => {
                    match DIGITS.iter().position(|d| d == key || Some(*d) == *physical_key) {
                        Some(n) => {
                            number = Some(n);
                            false
                        }
                        None => true,
                    }
                }
                _ => true,
            });
            (
                i.consume_key(Modifiers::COMMAND, Key::Comma),
                i.consume_key(Modifiers::COMMAND, Key::T),
                i.consume_key(Modifiers::COMMAND, Key::W),
                cycle && !shift,
                cycle && shift,
                number,
            )
        });
        if settings {
            self.settings_open = !self.settings_open;
        }
        if self.settings_open {
            return; // the settings page has its own keys (Escape closes it)
        }
        if new {
            self.new_page = Some(new_page::NewPage { folder: self.ws.active_folder(), ..Default::default() });
        }
        if close {
            if self.new_page.is_some() {
                if !self.ws.tabs.is_empty() {
                    self.new_page = None;
                }
            } else if let Some(j) = self.file_shown {
                self.close_file(j, true);
            } else if self.ws.active_tab().is_some_and(|t| !t.busy()) {
                // A tab that works or waits for an approval closes only from its ×: a key is too easy to hit.
                self.ws.close(self.ws.active);
            }
        }
        let count = self.ws.tabs.len(); // after a close
        if count > 0 && (cycle || back || number.is_some()) {
            self.ws.active = tab_after(self.ws.active, count, number, back);
            self.new_page = None;
            self.file_shown = None;
        }
        // Escape stops the run, unless it is closing something else: the search, a menu, a question over the window, the
        // New conversation page, or a field other than the composer's editor.
        let (focus, menu) = style::keys_before(&ctx);
        let free = self.new_page.is_none()
            && self.file_shown.is_none()
            && !palette::is_open(&ctx)
            && !menu
            && !egui::Popup::is_any_open(&ctx)
            && ctx.memory(|m| m.top_modal_layer().is_none());
        // The search open: Escape closes it, wherever the focus is.
        if free && let Some(tab) = self.ws.active_tab() {
            let mut find = search::get(&ctx, tab.id);
            if find.open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                find.open = false;
                find.jump = false;
                search::set(&ctx, tab.id, find);
                return;
            }
        }
        if free
            && let Some(tab) = self.ws.active_tab()
            && tab.t.state().is_running()
            && (focus.is_none() || focus == Some(composer::editor_id(tab.id)))
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            tab.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::tab_after;

    #[test]
    fn tab_keys_go_round_and_stop_at_the_last() {
        assert_eq!(tab_after(0, 3, None, false), 1);
        assert_eq!(tab_after(2, 3, None, false), 0); // Ctrl+Tab past the last: the first
        assert_eq!(tab_after(0, 3, None, true), 2); // Ctrl+Shift+Tab before the first: the last
        assert_eq!(tab_after(1, 3, Some(0), false), 0); // Ctrl+1
        assert_eq!(tab_after(1, 3, Some(6), false), 2); // Ctrl+7 with 3 tabs: the last
        assert_eq!(tab_after(0, 12, Some(8), false), 11); // Ctrl+9: the last, however many
        assert_eq!(tab_after(5, 2, None, false), 0); // a stale index stays in range
    }
}
