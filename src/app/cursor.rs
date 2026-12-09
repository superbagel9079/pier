//! Pier's pointers: one family drawn for it, in the theme's text colour edged in its background's so it reads on
//! anything; a red mark only on what cannot be used. What answers a click keeps the arrow, as in Windows.
//!
//! Windows draws the pointer, and winit only knows its own: each frame Pier takes the pointer egui asked for, leaves
//! winit on the arrow (so it never changes it), and answers Windows' WM_SETCURSOR itself with its drawing.

use eframe::egui::{self, Color32, CursorIcon};

/// The pointers Pier draws; egui's others come down to these.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Arrow,
    Text,
    Move,
    Across,
    UpDown,
    /// Top left to bottom right.
    DiagonalDown,
    DiagonalUp,
    /// Pi works; everything still answers. Its ring turns: one of BUSY_FRAMES steps of a turn.
    Busy(u8),
    No,
    Hidden,
}

fn kind(icon: CursorIcon) -> Kind {
    use CursorIcon::*;
    match icon {
        Text | VerticalText => Kind::Text,
        Grab | Grabbing | Move | AllScroll => Kind::Move,
        ResizeHorizontal | ResizeEast | ResizeWest | ResizeColumn => Kind::Across,
        ResizeVertical | ResizeNorth | ResizeSouth | ResizeRow => Kind::UpDown,
        ResizeNwSe | ResizeNorthWest | ResizeSouthEast => Kind::DiagonalDown,
        ResizeNeSw | ResizeNorthEast | ResizeSouthWest => Kind::DiagonalUp,
        Progress | Wait => Kind::Busy(0),
        NotAllowed | NoDrop => Kind::No,
        None => Kind::Hidden,
        _ => Kind::Arrow,
    }
}

/// The busy ring's steps in a turn, a turn a second (as Pier's own spinner).
const BUSY_FRAMES: u8 = 12;

/// The drawings' square; drawn at 32 px at 100 % scale, so the arrow is about as tall as Windows' own.
const VIEW: f32 = 28.0;

/// The colours a pointer is drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Ink {
    fg: Color32,
    edge: Color32,
    red: Color32,
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// `kind` as SVG, and its hot spot in the drawing's square.
fn drawing(kind: Kind, ink: Ink) -> (String, (f32, f32)) {
    let (f, e, r) = (hex(ink.fg), hex(ink.edge), hex(ink.red));
    let arrow = || {
        format!(
            "<path d='M5 3v15.5l4.2-3.9 2.9 6.4 2.6-1.2-2.9-6.2 5.9-.4z' fill='{f}' stroke='{e}' stroke-width='1.5' stroke-linejoin='round'/>"
        )
    };
    // A line drawing edged in the background: drawn wide in it, then thin in the text colour.
    let lines = |d: &str| {
        format!(
            "<g fill='none' stroke-linecap='round' stroke-linejoin='round'><path d='{d}' stroke='{e}' stroke-width='4'/><path d='{d}' stroke='{f}' stroke-width='1.8'/></g>"
        )
    };
    let across = |turn: i32| {
        let both = lines("M5 14h18M8 11l-3 3 3 3M20 11l3 3-3 3M14 9v10");
        format!("<g transform='rotate({turn} 14 14)'>{both}</g>")
    };
    let centre = (14.0, 14.0);
    let tip = (5.0, 3.0);
    match kind {
        Kind::Arrow | Kind::Hidden => (arrow(), tip),
        Kind::Text => (lines("M11 6h6M11 22h6M14 6v16"), centre),
        Kind::Move => (lines("M14 5v18M5 14h18M11 8l3-3 3 3M11 20l3 3 3-3M8 11l-3 3 3 3M20 11l3 3-3 3"), centre),
        Kind::Across => (across(0), centre),
        Kind::UpDown => (across(90), centre),
        Kind::DiagonalDown => (across(45), centre),
        Kind::DiagonalUp => (across(-45), centre),
        Kind::Busy(step) => (
            format!(
                "{}<circle cx='21' cy='21' r='4.5' fill='none' stroke='{e}' stroke-width='4'/><path d='M21 16.5a4.5 4.5 0 1 1-4.5 4.5' fill='none' stroke='{f}' stroke-width='2' stroke-linecap='round' transform='rotate({} 21 21)'/>",
                arrow(),
                u32::from(step) * 360 / u32::from(BUSY_FRAMES)
            ),
            tip,
        ),
        Kind::No => (
            format!(
                "{}<circle cx='21' cy='21' r='5.5' fill='{e}'/><circle cx='21' cy='21' r='4' fill='none' stroke='{r}' stroke-width='1.6'/><path d='M18.2 23.8l5.6-5.6' stroke='{r}' stroke-width='1.6'/>",
                arrow()
            ),
            tip,
        ),
    }
}

/// `kind` drawn `px` pixels square: its pixels as RGBA (not premultiplied), and its hot spot in pixels.
fn render(kind: Kind, ink: Ink, px: u32) -> Option<(Vec<u8>, (u32, u32))> {
    let (body, (hx, hy)) = drawing(kind, ink);
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {VIEW} {VIEW}'>{body}</svg>");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let scale = px as f32 / VIEW;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    let hot = |v: f32| ((v * scale).round() as u32).min(px - 1);
    Some((rgba, (hot(hx), hot(hy))))
}

/// Last in the frame: the pointer egui asked for, shown as Pier draws it (where Pier can; egui's own otherwise).
pub fn take(ctx: &egui::Context, frame: &eframe::Frame) {
    let icon = ctx.output(|o| o.cursor_icon);
    let dark = ctx.global_style().visuals.dark_mode;
    let t = super::style::Theme::settled(dark);
    let ink = Ink { fg: t.fg, edge: t.bg, red: t.red };
    let px = (32.0 * ctx.native_pixels_per_point().unwrap_or(1.0)).round().clamp(16.0, 256.0) as u32;
    let inside = ctx.pointer_hover_pos().is_some();
    let mut kind = kind(icon);
    if kind == Kind::Busy(0) && !super::motion::reduced() {
        // The ring turns: the step of the turn now, the next drawn when it is due.
        let time = ctx.input(|i| i.time);
        kind = Kind::Busy(((time.fract() * f64::from(BUSY_FRAMES)) as u8).min(BUSY_FRAMES - 1));
        if inside {
            ctx.request_repaint_after(std::time::Duration::from_millis(1000 / u64::from(BUSY_FRAMES)));
        }
    }
    if imp::show(frame, kind, ink, px, inside) {
        ctx.output_mut(|o| o.cursor_icon = CursorIcon::Default);
    }
}

#[cfg(windows)]
mod imp {
    use super::{Ink, Kind, render};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, DestroyIcon, HCURSOR, HTCLIENT, ICONINFO, SetCursor, WM_SETCURSOR,
    };

    /// What WM_SETCURSOR shows over the window's inside: a cursor, 0 for none (hidden), or `THEIRS`.
    static SHOWN: AtomicIsize = AtomicIsize::new(THEIRS);
    const THEIRS: isize = -1;

    #[derive(Default)]
    struct State {
        /// The window, once Pier answers its WM_SETCURSOR; `None` before, `Some(0)` if that failed.
        window: Option<isize>,
        /// The colours and size the cursors were drawn for.
        drawn: Option<(Ink, u32)>,
        cursors: HashMap<Kind, isize>,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }

    /// Shows `kind`; `false` when Pier cannot draw the pointer (egui's then stays).
    pub fn show(frame: &eframe::Frame, kind: Kind, ink: Ink, px: u32, inside: bool) -> bool {
        STATE.with_borrow_mut(|s| {
            let window = *s.window.get_or_insert_with(|| subclass(frame).unwrap_or(0));
            if window == 0 {
                return false;
            }
            if s.drawn != Some((ink, px)) {
                for (_, c) in s.cursors.drain() {
                    // SAFETY: a cursor Pier made and no longer shows (SHOWN is replaced below before any use).
                    unsafe { DestroyIcon(c as HCURSOR) };
                }
                s.drawn = Some((ink, px));
            }
            let cursor = match kind {
                Kind::Hidden => 0,
                k => *s.cursors.entry(k).or_insert_with(|| make(k, ink, px)),
            };
            if cursor == 0 && kind != Kind::Hidden {
                SHOWN.store(THEIRS, Ordering::Relaxed);
                return false;
            }
            let before = SHOWN.swap(cursor, Ordering::Relaxed);
            if before != cursor && inside {
                // SAFETY: SetCursor with a cursor of Pier's (or none), on the window's own thread.
                unsafe { SetCursor(cursor as HCURSOR) };
            }
            true
        })
    }

    /// Pier answers the window's WM_SETCURSOR from now on.
    fn subclass(frame: &eframe::Frame) -> Option<isize> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let handle = frame.window_handle().ok()?;
        let RawWindowHandle::Win32(w) = handle.as_raw() else { return None };
        let hwnd = w.hwnd.get();
        // SAFETY: Pier's own live window, on its own thread; the procedure lives as long as the program.
        let ok = unsafe { SetWindowSubclass(hwnd as HWND, Some(procedure), 0x5049_4552, 0) };
        (ok != 0).then_some(hwnd)
    }

    unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_SETCURSOR && (lparam & 0xFFFF) as u32 == HTCLIENT {
            let cursor = SHOWN.load(Ordering::Relaxed);
            if cursor != THEIRS {
                // SAFETY: a cursor Pier made and keeps while it is SHOWN (or none).
                unsafe { SetCursor(cursor as HCURSOR) };
                return 1;
            }
        }
        // SAFETY: the message passed on, as received.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    /// A Windows cursor of `kind`; 0 if it could not be made.
    fn make(kind: Kind, ink: Ink, px: u32) -> isize {
        let Some((rgba, (hx, hy))) = render(kind, ink, px) else { return 0 };
        let side = px as i32;
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side, // top down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        // SAFETY: a zeroed BITMAPINFO is valid (plain integers); its header is set right after.
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = header;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: a 32-bit DIB of px × px; `bits` receives its pixels, px × px × 4 bytes.
        let color = unsafe { CreateDIBSection(std::ptr::null_mut(), &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0) };
        if color.is_null() || bits.is_null() {
            return 0;
        }
        // SAFETY: `bits` holds px × px pixels of 4 bytes, written as BGRA.
        let pixels = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), rgba.len()) };
        for (to, from) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
            to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
        }
        // The mask: all clear, the colour's alpha says what shows. Rows are padded to 16 bits.
        let row = px.div_ceil(16) as usize * 2;
        let zeros = vec![0u8; row * px as usize];
        // SAFETY: a 1-bit bitmap of px × px from `zeros`, which holds every row.
        let mask = unsafe { CreateBitmap(side, side, 1, 1, zeros.as_ptr().cast()) };
        let icon = ICONINFO { fIcon: 0, xHotspot: hx, yHotspot: hy, hbmMask: mask, hbmColor: color };
        // SAFETY: both bitmaps are live; the cursor copies them, so they are deleted right after.
        let cursor = unsafe { CreateIconIndirect(&icon) };
        // SAFETY: bitmaps Pier made and no longer uses.
        unsafe {
            DeleteObject(color);
            DeleteObject(mask);
        }
        cursor as isize
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Ink, Kind};
    pub fn show(_frame: &eframe::Frame, _kind: Kind, _ink: Ink, _px: u32, _inside: bool) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink() -> Ink {
        Ink { fg: Color32::WHITE, edge: Color32::BLACK, red: Color32::RED }
    }

    #[test]
    fn every_pointer_draws_with_its_hot_spot_on_the_drawing() {
        for kind in [
            Kind::Arrow,
            Kind::Text,
            Kind::Move,
            Kind::Across,
            Kind::UpDown,
            Kind::DiagonalDown,
            Kind::DiagonalUp,
            Kind::Busy(0),
            Kind::Busy(5),
            Kind::No,
        ] {
            let (rgba, (x, y)) = render(kind, ink(), 32).expect("drawn");
            assert_eq!(rgba.len(), 32 * 32 * 4);
            let seen = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
            assert!(seen > 30, "{kind:?}: {seen} pixels");
            // The hot spot is on the drawing, or right by it (the arrow's tip, a line's centre).
            let near =
                (y.saturating_sub(1)..=y + 1).any(|y| (x.saturating_sub(1)..=x + 1).any(|x| rgba[((y * 32 + x) * 4 + 3) as usize] > 0));
            assert!(near, "{kind:?}: hot spot ({x}, {y}) off the drawing");
        }
    }

    #[test]
    fn clickable_keeps_the_arrow_and_nothing_takes_the_accent() {
        assert_eq!(kind(CursorIcon::PointingHand), Kind::Arrow);
        // Only the text colour, its edge and, on what cannot be used, red.
        for k in [Kind::Arrow, Kind::Across, Kind::Busy(3)] {
            let (rgba, _) = render(k, ink(), 32).unwrap();
            let solid: Vec<_> = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 255).map(|p| (p[0], p[1], p[2])).collect();
            assert!(solid.iter().all(|&c| c == (255, 255, 255) || c == (0, 0, 0) || c.0 == c.1 && c.1 == c.2), "{k:?}");
        }
    }
}
