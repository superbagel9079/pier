//! The egui window: draws the workspace (tabs, start screen, menus) and asks the user. No session logic here:
//! that lives in `pier::workspace`, so the interface can be reworked without touching what Pier does.

mod approvals;
mod composer;
mod cursor;
mod diff_view;
mod icons;
mod info;
mod markdown;
mod menu;
mod motion;
mod new_page;
mod palette;
mod picture;
#[cfg(test)]
mod preview;
mod queue_view;
mod settings_page;
mod sidebar;
mod status_bar;
pub mod style;
mod transcript_view;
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
    /// The Settings page replaces the middle column while open.
    settings_open: bool,
    /// The window was made see-through when it opened (a material other than Solid, with DirectX 12).
    see_through: bool,
}

impl PierApp {
    pub fn new(pi_args: Vec<String>, settings: Settings, settings_error: Option<String>, see_through: bool) -> Self {
        let kept = Duration::from_secs(settings.restore_points_days.max(1) * 24 * 3600);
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
            settings_open: false,
            see_through,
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
        if let Some(why) = self.ws.attention(focused).filter(wanted) {
            let kind = match why {
                Attention::Approval => egui::UserAttentionType::Critical,
                Attention::RunEnded => egui::UserAttentionType::Informational,
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(kind));
        }
        let waiting = self.ws.waiting_approvals();
        let title = if waiting == 0 { "Pier".to_owned() } else { format!("Pier · {waiting} waiting for approval") };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// The Presets submenu (of the conversations' options menu).
    fn presets_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Presets", |ui| self.presets_items(ui));
    }

    /// The presets, one click opens a new conversation launched with one; then Edit presets….
    fn presets_items(&mut self, ui: &mut egui::Ui) {
        let mut pick = None;
        match &self.presets {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Ok(list) if list.is_empty() => {
                ui.weak("No presets yet. Edit presets… creates an example file.");
            }
            Ok(list) => {
                for (i, p) in list.iter().enumerate() {
                    if ui.button(&p.name).tip(p.args().join(" ")).clicked() {
                        pick = Some(i);
                        ui.close();
                    }
                }
            }
        }
        ui.separator();
        if ui.button("Edit presets…").clicked() {
            if let Err(e) = presets::ensure_file().and_then(|p| open_in_editor(&p)) {
                self.presets = Err(format!("cannot open presets.json: {e}"));
            }
            ui.close();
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
        self.ws.update(Instant::now());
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
            window::frame(frame, ui.visuals().dark_mode, self.see_through.then_some(self.settings.material));
        }
        self.draw(ui);
        // After the panels, so a click's answer leaves in the same frame.
        self.ws.flush();
        // Last: the pointer the frame asked for, drawn as Pier's.
        cursor::take(ui.ctx(), frame);
    }
}

impl PierApp {
    /// pier-interface's window: the rail of icons, the conversations by folder, the conversation (or the New
    /// conversation page) under its head and tabs, and what waits for the user on the right. Settings take the whole
    /// window, as there.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let backdrop = style::backdrop(ui);
        let window = ui.ctx().content_rect();
        window::drag_area(ui);
        self.shortcuts(ui);
        self.palette(ui);
        if self.settings_open {
            self.settings_page(ui);
            style::paint_background(ui, backdrop, &self.settings, window, self.see_through);
            window::controls(ui);
            return;
        }
        let width = ui.available_width();
        let narrow = width < sidebar::MIN_WINDOW;
        // Wide: shown unless hidden from the rail; narrow: only when asked for.
        let sidebar_shown = narrow == self.sidebar_open;
        self.rail(ui, sidebar_shown);
        if sidebar_shown {
            self.sidebar(ui);
        }
        // Folded away while it would only say there is nothing to show: no conversation, nothing waiting.
        let info_shown = width >= info::MIN_WINDOW && !info::hidden(ui) && self.info_has_content();
        if info_shown {
            info::show(&mut self.ws, ui, self.new_page.is_some());
        }
        self.head(ui, info_shown);
        // What the panels left: the conversation, lit alone when the gradient does not go around the window.
        let lit = if self.settings.gradient_around { window } else { ui.available_rect_before_wrap() };
        style::paint_background(ui, backdrop, &self.settings, lit, self.see_through);
        // A veil of the theme's colour under the reading column, over a busy backdrop: text stays legible.
        let middle = ui.available_rect_before_wrap();
        let column = egui::Rect::from_center_size(
            middle.center(),
            egui::vec2((transcript_view::COLUMN + 96.0).min(middle.width()), middle.height()),
        );
        style::paint_veil(ui, &self.settings, column);
        if self.new_page.is_some() || self.ws.tabs.is_empty() {
            self.new_page(ui);
        } else if let Some(tab) = self.ws.active_tab() {
            let conversation = ui.available_rect_before_wrap();
            // Working, not waiting on you: the pointer says so over the conversation (everything still answers).
            let working = tab.t.state() == pier::session::state::State::Running;
            queue_view::show(tab, ui);
            composer::show(tab, ui, self.settings.send_with_ctrl_enter);
            approvals::show(tab, ui);
            transcript_view::show(tab, ui, self.settings.fold_runs);
            if working && ui.rect_contains_pointer(conversation) && ui.ctx().output(|o| o.cursor_icon) == egui::CursorIcon::Default {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Progress);
            }
        }
        window::controls(ui);
    }

    /// The right column has something to show: a conversation's details, or an approval waiting.
    fn info_has_content(&self) -> bool {
        (self.new_page.is_none() && !self.ws.tabs.is_empty()) || self.ws.any_approval_pending()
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
            } else if self.ws.active_tab().is_some_and(|t| !t.busy()) {
                // A tab that works or waits for an approval closes only from its ×: a key is too easy to hit.
                self.ws.close(self.ws.active);
            }
        }
        let count = self.ws.tabs.len(); // after a close
        if count > 0 && (cycle || back || number.is_some()) {
            self.ws.active = tab_after(self.ws.active, count, number, back);
            self.new_page = None;
        }
        // Escape stops the run, unless it is closing something else: the search, a menu, the New conversation page, or
        // a field other than the composer's editor.
        let free = self.new_page.is_none() && !palette::is_open(&ctx) && !egui::Popup::is_any_open(&ctx);
        if free && let Some(tab) = self.ws.active_tab() {
            let focus = ctx.memory(|m| m.focused());
            if tab.t.state().is_running()
                && (focus.is_none() || focus == Some(composer::editor_id(ui, tab.id)))
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                tab.stop();
            }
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
