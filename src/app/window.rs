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
    let response = ui.interact(strip, egui::Id::NULL.with("window_drag"), egui::Sense::click_and_drag());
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
            let fill = if close { egui::Color32::from_rgb(196, 43, 28) } else { t.tint(t.fg, 0.10) };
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
        let response = ui.interact(rect, egui::Id::NULL.with(("window_edge", i)), egui::Sense::drag()).on_hover_cursor(cursor);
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
            Material::Solid | Material::Clear => 1,
            Material::Mica => 2,
            Material::Acrylic => 3,
            Material::MicaAlt => 4,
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

#[cfg(not(windows))]
pub fn frame(_frame: &eframe::Frame, _dark: bool, _material: Option<pier::settings::Material>) {}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, ViewportCommand, ViewportId};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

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
