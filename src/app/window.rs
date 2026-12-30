//! Pier's own title bar: the window has none from Windows, so its top strip moves it (a double click maximizes),
//! its edges resize it, and minimize, maximize and close sit at the top right, drawn as Pier's other buttons.

use super::style;
use eframe::egui::{self, CursorIcon, ResizeDirection, ViewportCommand};

/// The three buttons' width together; the head leaves it free when the right side is hidden.
pub const CONTROLS_WIDTH: f32 = 3.0 * BUTTON.x;
const BUTTON: egui::Vec2 = egui::vec2(46.0, 40.0);
/// How far in from an edge the pointer resizes the window.
const EDGE: f32 = 5.0;

fn maximized(ui: &egui::Ui) -> bool {
    ui.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// The top strip moves the window: taken before the panels, so their own buttons, laid over it, still answer.
pub fn drag_area(ui: &egui::Ui) {
    let window = ui.ctx().content_rect();
    let strip = egui::Rect::from_min_size(window.min, egui::vec2(window.width(), BUTTON.y));
    let response = ui.interact(strip, egui::Id::NULL.with("window_drag"), egui::Sense::CLICK | egui::Sense::DRAG);
    if response.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized(ui)));
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Minimize, maximize (restore) and close at the top right, then the edges that resize; last, so they are on top.
pub fn controls(ui: &mut egui::Ui) {
    let window = ui.ctx().content_rect();
    let max = maximized(ui);
    let t = style::theme(ui);
    let buttons =
        [("Minimize", Glyph::Minimize), (if max { "Restore" } else { "Maximize" }, Glyph::Maximize(max)), ("Close", Glyph::Close)];
    for (i, (name, glyph)) in buttons.into_iter().enumerate() {
        let min = egui::pos2(window.right() - (3 - i) as f32 * BUTTON.x, window.top());
        let rect = egui::Rect::from_min_size(min, BUTTON);
        let response = ui.interact(rect, egui::Id::NULL.with(("window_button", i)), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let hot = response.hovered();
        let close = matches!(glyph, Glyph::Close);
        if hot {
            let fill = if close { egui::Color32::from_rgb(196, 43, 28) } else { t.wash(0.10) };
            ui.painter().rect_filled(rect, 0, fill);
        }
        let color = if hot && close {
            egui::Color32::WHITE
        } else if hot {
            t.fg
        } else {
            t.dim
        };
        glyph.paint(ui.painter(), rect.center(), color);
        style::focus_ring(ui, &response, rect);
        if response.clicked() {
            ui.ctx().send_viewport_cmd(match glyph {
                Glyph::Minimize => ViewportCommand::Minimized(true),
                Glyph::Maximize(on) => ViewportCommand::Maximized(!on),
                Glyph::Close => ViewportCommand::Close,
            });
        }
    }
    if !max {
        resize_edges(ui, window);
    }
}

/// The window's edges and corners, a few pixels in: dragging one resizes the window.
fn resize_edges(ui: &egui::Ui, w: egui::Rect) {
    use ResizeDirection::*;
    let (e, c) = (EDGE, 2.0 * EDGE);
    let span = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1));
    let zones = [
        (North, span(w.left() + c, w.top(), w.right() - c, w.top() + e), CursorIcon::ResizeVertical),
        (South, span(w.left() + c, w.bottom() - e, w.right() - c, w.bottom()), CursorIcon::ResizeVertical),
        (West, span(w.left(), w.top() + c, w.left() + e, w.bottom() - c), CursorIcon::ResizeHorizontal),
        (East, span(w.right() - e, w.top() + c, w.right(), w.bottom() - c), CursorIcon::ResizeHorizontal),
        (NorthWest, span(w.left(), w.top(), w.left() + c, w.top() + c), CursorIcon::ResizeNwSe),
        (SouthEast, span(w.right() - c, w.bottom() - c, w.right(), w.bottom()), CursorIcon::ResizeNwSe),
        (NorthEast, span(w.right() - c, w.top(), w.right(), w.top() + c), CursorIcon::ResizeNeSw),
        (SouthWest, span(w.left(), w.bottom() - c, w.left() + c, w.bottom()), CursorIcon::ResizeNeSw),
    ];
    for (i, (direction, rect, cursor)) in zones.into_iter().enumerate() {
        let response = ui.interact(rect, egui::Id::NULL.with(("window_edge", i)), egui::Sense::DRAG).on_hover_cursor(cursor);
        if response.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Minimize,
    /// Whether the window is maximized (two squares: restore).
    Maximize(bool),
    Close,
}

impl Glyph {
    /// Windows' own caption glyphs, 10 px, in hairlines.
    fn paint(self, painter: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        let stroke = egui::Stroke::new(1.0, color);
        let square = |center: egui::Pos2, size: f32| egui::Rect::from_center_size(center, egui::vec2(size, size));
        match self {
            Glyph::Minimize => {
                painter.hline(c.x - 5.0..=c.x + 5.0, c.y, stroke);
            }
            Glyph::Maximize(false) => {
                painter.rect_stroke(square(c, 10.0), 0, stroke, egui::StrokeKind::Inside);
            }
            Glyph::Maximize(true) => {
                painter.rect_stroke(square(c + egui::vec2(-1.0, 1.0), 8.0), 0, stroke, egui::StrokeKind::Inside);
                let back = square(c + egui::vec2(1.0, -1.0), 8.0);
                painter.hline(back.left() + 2.0..=back.right(), back.top() + 0.5, stroke);
                painter.vline(back.right() - 0.5, back.top()..=back.bottom() - 2.0, stroke);
            }
            Glyph::Close => {
                painter.line_segment([c + egui::vec2(-5.0, -5.0), c + egui::vec2(5.0, 5.0)], stroke);
                painter.line_segment([c + egui::vec2(5.0, -5.0), c + egui::vec2(-5.0, 5.0)], stroke);
            }
        }
    }
}

/// On the first frame, and again when the look changes: the window's rounded corners and shadow (it has no frame of
/// its own), dark or light for what Windows still draws of it, and the material behind it. `material` is `None` for a
/// window that was not made see-through: Windows' backdrop would not show through it.
#[cfg(windows)]
pub fn frame(frame: &eframe::Frame, dark: bool, material: Option<pier::settings::Material>) {
    use pier::settings::Material;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::Controls::MARGINS;
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(w) = handle.as_raw() else { return };
    let hwnd = w.hwnd.get() as _;
    if HWND.swap(w.hwnd.get(), std::sync::atomic::Ordering::Relaxed) != w.hwnd.get() {
        client_on_window(hwnd);
    }
    let set = |attribute: i32, value: i32| {
        // SAFETY: a DWM call on Pier's own live window, with a pointer to a local that outlives it.
        unsafe { DwmSetWindowAttribute(hwnd, attribute as u32, (&raw const value).cast(), 4) };
    };
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
    // DWMWA_SYSTEMBACKDROP_TYPE (Windows 11 22H2 and later; ignored before): 1 none, 2 Mica, 3 Acrylic, 4 Mica Alt.
    const SYSTEMBACKDROP_TYPE: i32 = 38;
    if let Some(material) = material {
        let backdrop = match material {
            // Mica and Acrylic are no longer offered: none.
            Material::Solid | Material::Clear | Material::Mica | Material::Acrylic => 1,
        };
        set(SYSTEMBACKDROP_TYPE, backdrop);
    }
    // A see-through window gets Windows' frame across all of it, where the backdrop is drawn; otherwise a frame of one
    // pixel gives the window its shadow back.
    let margins = if material.is_some_and(|m| m != Material::Clear) {
        // From the bottom edge up, over the whole window: a frame from the top would get Windows' own caption buttons,
        // drawn over Pier's.
        MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 1 << 15 }
    } else {
        MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 }
    };
    // SAFETY: a DWM call on Pier's own live window, with a pointer to a local that outlives it.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
}

/// Makes the window's client area the window itself, as it is when maximized. For a window without Windows' frame,
/// winit moves the client area 1 px down (from 1 px below the window's top to 1 px past its bottom), for the shadow;
/// Windows then squeezes Pier's picture, as tall as the window, into the 1 px shorter part of it that shows. Each row
/// lands a little further between two rows of the screen down the window, and text is blurred up and down by it (by
/// half a pixel half way down: measured on screen, 1 px over 600). The shadow does not need it: `frame`'s margin of
/// the DWM frame gives it back.
#[cfg(windows)]
fn client_on_window(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        WM_NCCALCSIZE, WM_PAINT,
    };
    unsafe extern "system" fn calc_size(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
        if message == WM_PAINT {
            hand_on_timers();
        }
        if message != WM_NCCALCSIZE || wparam == 0 {
            // SAFETY: the message as Windows sent it, passed on.
            return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        }
        // SAFETY: with `wparam` set, `lparam` points to the NCCALCSIZE_PARAMS Windows owns for this message.
        let params = unsafe { &mut *(lparam as *mut NCCALCSIZE_PARAMS) };
        let window = params.rgrc[0];
        // SAFETY: as above; winit's handler fills in the client area.
        let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        let client = &mut params.rgrc[0];
        // Only winit's 1 px move is undone: maximized (the work area) and full screen are left as they are.
        let moved = client.left == window.left
            && client.right == window.right
            && client.top == window.top + 1
            && client.bottom == window.bottom + 1;
        if moved {
            *client = window;
        }
        result
    }
    // SAFETY: Pier's own live window, on the thread that made it (eframe's); the procedure stays for its lifetime.
    unsafe {
        SetWindowSubclass(hwnd, Some(calc_size), 1, 0);
        // Windows works the client area out again, through `calc_size`.
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Windows' "Transparency effects" (Personalisation, Colours). Off, Windows fills what a window leaves see-through
/// with a plain colour, and draws Mica and Acrylic as one too: Pier's window stays opaque.
#[cfg(windows)]
pub fn transparency_effects() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("EnableTransparency"));
    let (mut value, mut size) = (1u32, 4u32);
    // SAFETY: reads one DWORD into a local, its size given; the names are NUL-terminated and outlive the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    // No value: Windows' default, on.
    status != 0 || value != 0
}

#[cfg(not(windows))]
pub fn transparency_effects() -> bool {
    true
}

/// Whether the window was made see-through when it opened (it cannot change until Pier starts again).
static OPENED_SEE_THROUGH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_opened_see_through(on: bool) {
    OPENED_SEE_THROUGH.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Could this window draw text per sub-pixel (wgpu with dual-source blending)? Set once at start.
static SUBPIXEL_POSSIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_subpixel_possible(on: bool) {
    SUBPIXEL_POSSIBLE.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn subpixel_possible() -> bool {
    SUBPIXEL_POSSIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn opened_see_through() -> bool {
    OPENED_SEE_THROUGH.load(std::sync::atomic::Ordering::Relaxed)
}

/// Hands on the timers that are due, before a frame is drawn. Windows gives a thread its timers after its paints, so while
/// Pier drew one frame after another they waited. The glide of a touchpad, once the fingers left it, came with them:
/// nothing for 0.3 s, then thousands of points in one frame.
#[cfg(windows)]
fn hand_on_timers() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, WM_TIMER};
    /// The timers of Windows' own controls and gestures (not in its headers).
    const WM_SYSTIMER: u32 = 0x0118;
    // SAFETY: MSG is plain data; PeekMessageW fills it before it is dispatched, on the thread that owns the window.
    unsafe {
        let mut due: MSG = std::mem::zeroed();
        // A few at most: a slow one, due again by its end, must not hold the frame.
        for _ in 0..8 {
            if PeekMessageW(&mut due, std::ptr::null_mut(), WM_TIMER, WM_SYSTIMER, PM_REMOVE) == 0 {
                break;
            }
            DispatchMessageW(&due);
        }
    }
}

/// A see-through window is presented through DirectComposition, whose swap chain does not wait for the screen: left
/// alone, Pier drew 600 frames a second for a screen showing 60 to 240. Before each frame, waits until one refresh of
/// the window's screen has passed since the last (a little less, so the screen's own pace still leads).
pub fn pace() {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    // The last frame's start, the screen's rate and when it was asked (once a second: the window may change screen).
    static LAST: Mutex<Option<(Instant, f64, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = Instant::now();
    let (mut hz, mut asked) = (60.0, now - Duration::from_secs(2));
    if let Some((at, rate, when)) = *last {
        (hz, asked) = (rate, when);
        if let Some(wait) = Duration::from_secs_f64(0.97 / hz).checked_sub(now - at) {
            std::thread::sleep(wait);
        }
    }
    let now = Instant::now();
    if now - asked >= Duration::from_secs(1) {
        (hz, asked) = (refresh_rate().unwrap_or(hz), now);
    }
    *last = Some((now, hz, asked));
}

/// The refresh rate of the screen Pier's window is on, in Hz.
#[cfg(windows)]
fn refresh_rate() -> Option<f64> {
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
    };
    let hwnd = hwnd()?;
    // SAFETY: zeroed plain-data structs with their sizes set; Windows writes into these locals only.
    unsafe {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), (&raw mut info).cast()) == 0 {
            return None;
        }
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) == 0 {
            return None;
        }
        (mode.dmDisplayFrequency > 1).then(|| f64::from(mode.dmDisplayFrequency))
    }
}

#[cfg(not(windows))]
fn refresh_rate() -> Option<f64> {
    None
}

/// Pier's window, once `frame` has seen it (0 before).
#[cfg(windows)]
static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Pier's window handle, for the Win32 calls that need it (where it lies on screen).
#[cfg(windows)]
pub fn hwnd() -> Option<windows_sys::Win32::Foundation::HWND> {
    let h = HWND.load(std::sync::atomic::Ordering::Relaxed);
    (h != 0).then_some(h as _)
}

/// Pier's icon, from pier.exe itself (build.rs), at the size Windows shows it: `SM_CXICON` in the taskbar, `SM_CXSMICON`
/// by the clock. None in the tests, whose program has no icon. Kept by the caller for as long as Pier runs.
#[cfg(windows)]
pub fn icon(
    hwnd: windows_sys::Win32::Foundation::HWND,
    size: windows_sys::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX,
) -> Option<windows_sys::Win32::UI::WindowsAndMessaging::HICON> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HMODULE, GetClassLongPtrW, GetSystemMetrics, IMAGE_ICON, LoadImageW};
    // SAFETY: Pier's own live window, whose class names the program it is in; number 1 there is the icon.
    let icon = unsafe {
        let side = GetSystemMetrics(size);
        LoadImageW(GetClassLongPtrW(hwnd, GCLP_HMODULE) as _, 1 as _, IMAGE_ICON, side, side, 0)
    };
    (!icon.is_null()).then_some(icon)
}

#[cfg(not(windows))]
pub fn frame(_frame: &eframe::Frame, _dark: bool, _material: Option<pier::settings::Material>) {}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, ViewportCommand, ViewportId};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The timers due go on before a frame, and nothing else is taken out of its turn.
    #[cfg(windows)]
    #[test]
    fn a_frame_hands_on_the_timers_that_wait() {
        use std::sync::atomic::{AtomicU32, Ordering};
        use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, MSG, PM_REMOVE, PeekMessageW, PostThreadMessageW, SetTimer, WM_APP};
        static RANG: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn ring(_: windows_sys::Win32::Foundation::HWND, _: u32, _: usize, _: u32) {
            RANG.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: a timer and a message of this test's own thread, and a MSG PeekMessageW fills.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE); // gives the thread its queue
            let timer = SetTimer(std::ptr::null_mut(), 0, 10, Some(ring));
            assert!(PostThreadMessageW(windows_sys::Win32::System::Threading::GetCurrentThreadId(), WM_APP, 0, 0) != 0);
            std::thread::sleep(std::time::Duration::from_millis(50));
            super::hand_on_timers();
            KillTimer(std::ptr::null_mut(), timer);
            assert!(RANG.load(Ordering::Relaxed) > 0, "the timer went on");
            assert!(PeekMessageW(&mut msg, std::ptr::null_mut(), WM_APP, WM_APP, PM_REMOVE) != 0, "the rest waits for its turn");
        }
    }

    /// The buttons send Windows' commands: what winit does with them is the window's own.
    #[test]
    fn buttons_send_the_window_commands() {
        for (name, wanted) in [
            ("Maximize", ViewportCommand::Maximized(true)),
            ("Minimize", ViewportCommand::Minimized(true)),
            ("Close", ViewportCommand::Close),
        ] {
            let mut harness = Harness::builder().with_size(egui::vec2(800.0, 500.0)).build_ui(super::controls);
            harness.get_by_label(name).click();
            harness.step();
            let sent = &harness.output().viewport_output[&ViewportId::ROOT].commands;
            assert!(sent.contains(&wanted), "{name}: {sent:?}");
        }
    }
}
