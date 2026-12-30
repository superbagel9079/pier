//! Windows notifications (the "balloon" of a notification-area icon, shown by Windows 10 and 11 as a toast): a
//! run that ends or an approval that waits while Pier's window is not looked at. The icon is added on the first
//! notification and removed when Pier closes. A click on either brings Pier forward (`clicked`).

use std::sync::atomic::{AtomicBool, Ordering};

/// A click on the notification or its icon that `clicked` has not told yet.
static CLICKED: AtomicBool = AtomicBool::new(false);

/// Whether the notification, or its icon, was clicked since the last call.
pub fn clicked() -> bool {
    CLICKED.swap(false, Ordering::Relaxed)
}

#[derive(Default)]
pub struct Notifier {
    /// The conversation the last notification was about, by its tab's id.
    pub about: Option<u64>,
    /// Pier's window, as Windows knows it.
    #[cfg(windows)]
    hwnd: Option<isize>,
    #[cfg(windows)]
    added: bool,
}

#[cfg(windows)]
mod win {
    use super::{CLICKED, Ordering};
    use crate::app::window;
    use eframe::egui;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK,
        NOTIFYICONDATAW, SetWindowSubclass, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IDI_APPLICATION, LoadIconW, SM_CXICON, SM_CXSMICON, SendMessageW, WM_APP, WM_LBUTTONUP, WM_SETICON,
    };

    /// The notification icon's id among Pier's window's.
    const ID: u32 = 1;
    /// What Windows sends Pier's window about the icon and its notification.
    pub const ABOUT_ICON: u32 = WM_APP + 1;
    /// Pier's egui, asleep while nothing happens: a click wakes it.
    static ASLEEP: OnceLock<egui::Context> = OnceLock::new();

    unsafe extern "system" fn hear(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
        if message != ABOUT_ICON {
            // SAFETY: the message as Windows sent it, passed on.
            return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        }
        if matches!(lparam as u32, NIN_BALLOONUSERCLICK | WM_LBUTTONUP) {
            CLICKED.store(true, Ordering::Relaxed);
            if let Some(ctx) = ASLEEP.get() {
                ctx.request_repaint();
            }
        }
        0
    }

    /// Pier's icon by the clock (an `HICON`).
    static ICON: OnceLock<isize> = OnceLock::new();

    /// Hears the clicks from now on, and gives the window Pier's icon.
    pub fn listen(hwnd: isize, ctx: &egui::Context) {
        let _ = ASLEEP.set(ctx.clone());
        // SAFETY: Pier's own live window, on the thread that made it; 2, as window.rs has 1.
        unsafe { SetWindowSubclass(hwnd as _, Some(hear), 2, 0) };
        for (which, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let Some(icon) = window::icon(hwnd as _, size) else { continue };
            // SAFETY: Pier's own window, and an icon that is never let go.
            unsafe { SendMessageW(hwnd as _, WM_SETICON, which as _, icon as _) };
            if which == ICON_SMALL {
                let _ = ICON.set(icon as isize);
            }
        }
    }

    /// `text` into a fixed UTF-16 field, cut to fit with its closing 0.
    fn fill(field: &mut [u16], text: &str) {
        let mut wide: Vec<u16> = text.encode_utf16().take(field.len() - 1).collect();
        // Not cut between the two halves of a character outside the BMP (an emoji).
        if wide.last().is_some_and(|u| (0xD800..=0xDBFF).contains(u)) {
            wide.pop();
        }
        field[..wide.len()].copy_from_slice(&wide);
        field[wide.len()] = 0;
    }

    fn data(hwnd: isize) -> NOTIFYICONDATAW {
        // SAFETY: a plain C struct, all zeros is its empty value.
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = hwnd as _;
        d.uID = ID;
        d
    }

    pub fn add(hwnd: isize) -> bool {
        let mut d = data(hwnd);
        d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        d.uCallbackMessage = ABOUT_ICON;
        // SAFETY: Windows' own application icon, when Pier's is missing.
        d.hIcon = ICON.get().map_or_else(|| unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }, |i| *i as _);
        fill(&mut d.szTip, "Pier");
        // SAFETY: a filled NOTIFYICONDATAW for Pier's own window.
        unsafe { Shell_NotifyIconW(NIM_ADD, &d) != 0 }
    }

    /// False when Windows no longer knows the icon (Explorer restarted): it is added again.
    pub fn show(hwnd: isize, title: &str, text: &str) -> bool {
        let mut d = data(hwnd);
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_INFO;
        fill(&mut d.szInfoTitle, title);
        fill(&mut d.szInfo, text);
        // SAFETY: as in `add`, for the icon added there.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) != 0 }
    }

    pub fn remove(hwnd: isize) {
        let d = data(hwnd);
        // SAFETY: as in `add`.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
    }
}

impl Notifier {
    /// Learns Pier's window from the frame (once).
    pub fn attach(&mut self, ctx: &eframe::egui::Context, frame: &eframe::Frame) {
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if self.hwnd.is_none()
                && let Ok(handle) = frame.window_handle()
                && let RawWindowHandle::Win32(w) = handle.as_raw()
            {
                self.hwnd = Some(w.hwnd.get());
                win::listen(w.hwnd.get(), ctx);
            }
        }
        #[cfg(not(windows))]
        let _ = (ctx, frame);
    }

    /// A notification about the tab of id `about`: `title` in bold, `text` under it (a line break for a second line).
    pub fn show(&mut self, about: u64, title: &str, text: &str) {
        self.about = Some(about);
        #[cfg(windows)]
        if let Some(hwnd) = self.hwnd {
            if !self.added {
                self.added = win::add(hwnd);
            }
            // Explorer restarted since: its notification area forgot the icon. Added again, once.
            if self.added && !win::show(hwnd, title, text) {
                self.added = win::add(hwnd) && win::show(hwnd, title, text);
            }
        }
        #[cfg(not(windows))]
        let _ = (title, text);
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let (Some(hwnd), true) = (self.hwnd, self.added) {
            win::remove(hwnd);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use windows_sys::Win32::UI::Shell::{NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE, SendMessageW};

    /// The message Windows sends for a click, to a window that only takes messages (never on screen).
    #[test]
    fn a_click_on_the_notification_is_heard() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let none = std::ptr::null_mut();
        // SAFETY: a window of this test's own, on this thread, gone at the end.
        unsafe {
            let hwnd = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, none, none, std::ptr::null());
            super::win::listen(hwnd as isize, &Default::default());
            SendMessageW(hwnd, super::win::ABOUT_ICON, 1, NIN_BALLOONTIMEOUT as isize);
            assert!(!super::clicked(), "it went away by itself");
            SendMessageW(hwnd, super::win::ABOUT_ICON, 1, NIN_BALLOONUSERCLICK as isize);
            assert!(super::clicked());
            assert!(!super::clicked(), "told once");
            DestroyWindow(hwnd);
        }
    }
}
