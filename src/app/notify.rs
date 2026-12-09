//! Windows notifications (the "balloon" of a notification-area icon, shown by Windows 10 and 11 as a toast): a
//! run that ends or an approval that waits while Pier's window is not looked at. The icon is added on the first
//! notification and removed when Pier closes.

#[derive(Default)]
pub struct Notifier {
    /// Pier's window, as Windows knows it.
    #[cfg(windows)]
    hwnd: Option<isize>,
    #[cfg(windows)]
    added: bool,
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HICON, GetClassLongPtrW, IDI_APPLICATION, LoadIconW};

    /// The notification icon's id among Pier's window's.
    const ID: u32 = 1;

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
        d.uFlags = NIF_ICON | NIF_TIP;
        // SAFETY: reads the icon of Pier's own live window class; falls back to Windows' application icon.
        unsafe {
            let own = GetClassLongPtrW(hwnd as _, GCLP_HICON);
            d.hIcon = if own != 0 { own as _ } else { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
        }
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
    pub fn attach(&mut self, frame: &eframe::Frame) {
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if self.hwnd.is_none()
                && let Ok(handle) = frame.window_handle()
                && let RawWindowHandle::Win32(w) = handle.as_raw()
            {
                self.hwnd = Some(w.hwnd.get());
            }
        }
        #[cfg(not(windows))]
        let _ = frame;
    }

    /// A notification: `title` in bold, `text` under it (a line break for a second line).
    pub fn show(&mut self, title: &str, text: &str) {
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
