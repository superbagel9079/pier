//! A picture opened over the window (a click on an attached or sent image): fitted to the window, the wheel zooms
//! toward the pointer, a drag moves it, a double click goes between fitted and actual size. Escape, the ×, or a
//! click beside it closes it.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, Color32};

#[derive(Clone)]
struct Open {
    texture: egui::TextureHandle,
    caption: String,
    /// Times the fitted size.
    zoom: f32,
    /// The picture's centre, from the window's, in points.
    pan: egui::Vec2,
}

fn id() -> egui::Id {
    egui::Id::NULL.with("image_viewer")
}

/// The most it zooms, times the picture's actual size.
const MOST: f32 = 8.0;

/// Opens the picture in `data` (base64, as sent to Pi); nothing when Pier cannot read it.
pub fn open(ctx: &egui::Context, data: &str, caption: impl Into<String>) {
    let Some(mut image) = pier::attach::unbase64(data).and_then(|b| image::load_from_memory(&b).ok()) else { return };
    // No bigger than the graphics card takes (a long screenshot can be taller).
    let side = u32::try_from(ctx.input(|i| i.max_texture_side)).unwrap_or(u32::MAX).max(1);
    if image.width() > side || image.height() > side {
        image = image.resize(side, side, image::imageops::FilterType::Triangle);
    }
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    let texture = ctx.load_texture("image_viewer", image, egui::TextureOptions::LINEAR);
    let open = Open { texture, caption: caption.into(), zoom: 1.0, pan: egui::Vec2::ZERO };
    ctx.data_mut(|d| d.insert_temp(id(), Some(open)));
    // The keys are the viewer's while it is open: Enter must not send the message being typed.
    ctx.memory_mut(egui::Memory::stop_text_input);
    ctx.request_repaint();
}

/// Whether a picture is open over the window.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Option<Open>>(id())).flatten().is_some()
}

fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp::<Option<Open>>(id(), None));
}

/// Draws the open picture, if any. Called before the rest of the window, so the wheel and Escape are its own.
pub fn show(ctx: &egui::Context) {
    let Some(mut open) = ctx.data(|d| d.get_temp::<Option<Open>>(id())).flatten() else { return };
    let (escape, wheel, pinch, pointer) = ctx.input_mut(|i| {
        let escape = i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
        let wheel = std::mem::take(&mut i.smooth_scroll_delta).y;
        (escape, wheel, i.zoom_delta(), i.pointer.hover_pos())
    });
    if escape {
        close(ctx);
        return;
    }
    let screen = ctx.content_rect();
    let [w, h] = open.texture.size().map(|v| v as f32);
    let ppp = ctx.pixels_per_point();
    let actual = egui::vec2(w, h) / ppp;
    let room = screen.shrink2(egui::vec2(48.0, 64.0)).size();
    let fit = (room.x / actual.x).min(room.y / actual.y).clamp(f32::EPSILON, 1.0);
    let most = (MOST / fit).max(1.0);

    let fade = ctx.animate_bool_with_time(id().with("shown"), true, 0.12);
    egui::Area::new(id().with("area")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let t = style::theme(ui);
        ui.set_min_size(screen.size());
        let back = ui.interact(screen, id().with("back"), egui::Sense::click_and_drag());
        ui.painter().rect_filled(screen, 0, Color32::from_black_alpha((200.0 * fade) as u8));

        // The wheel (or a pinch, Ctrl+wheel) zooms toward the pointer: the point under it stays under it.
        let factor = (wheel * 0.0025).exp() * pinch;
        if factor != 1.0 {
            let zoom = (open.zoom * factor).clamp(1.0, most);
            if let Some(p) = pointer {
                let from_centre = p - screen.center() - open.pan;
                open.pan -= from_centre * (zoom / open.zoom - 1.0);
            }
            open.zoom = zoom;
        }
        if back.dragged() {
            open.pan += back.drag_delta();
        }
        if back.double_clicked() {
            // Fitted ↔ actual size (or twice the fitted, for a picture smaller than the window).
            let full = (1.0 / fit).max(2.0).min(most);
            if open.zoom > 1.01 {
                open.zoom = 1.0;
                open.pan = egui::Vec2::ZERO;
            } else {
                if let Some(p) = pointer {
                    open.pan = -(p - screen.center()) * (full - 1.0);
                }
                open.zoom = full;
            }
        }
        let size = actual * fit * open.zoom;
        // Kept in sight: a zoomed picture may not leave more than half the window empty.
        let slack = ((size - screen.size()) / 2.0).max(egui::Vec2::ZERO);
        open.pan = open.pan.clamp(-slack, slack);
        if open.zoom <= 1.0 {
            open.pan = egui::Vec2::ZERO;
        }
        let rect = egui::Rect::from_center_size(screen.center() + open.pan, size);
        egui::Image::new((open.texture.id(), size)).tint(Color32::WHITE.gamma_multiply(fade)).paint_at(ui, rect);
        if back.hovered() {
            let icon = if open.zoom > 1.0 { egui::CursorIcon::Grab } else { egui::CursorIcon::Default };
            ctx.set_cursor_icon(if back.dragged() { egui::CursorIcon::Grabbing } else { icon });
        }

        // Its name and size, and the zoom, under it; how to use it in a hint beside.
        let percent = (fit * open.zoom * 100.0).round();
        let line = format!(
            "{}{}% · scroll to zoom, drag to move, double-click for actual size, Esc to close",
            caption_part(&open.caption),
            percent
        );
        let galley = ui.painter().layout_no_wrap(line, egui::FontId::proportional(12.0), Color32::from_white_alpha(200));
        let at = egui::pos2(screen.center().x - galley.size().x / 2.0, screen.bottom() - 32.0);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(at, galley.size()).expand2(egui::vec2(10.0, 5.0)),
            6,
            Color32::from_black_alpha(160),
        );
        ui.painter().galley(at, galley, Color32::WHITE);

        let x = egui::Rect::from_center_size(egui::pos2(screen.right() - 32.0, screen.top() + 72.0), egui::vec2(32.0, 32.0));
        let xr = ui.interact(x, id().with("close"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        xr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close the picture"));
        let xr = xr.tip("Close the picture (Escape)");
        let lit = style::hover_fade(ui, &xr, xr.hovered());
        ui.painter().circle_filled(x.center(), 16.0, style::mix(Color32::from_black_alpha(140), t.tint(t.fg, 0.25), lit));
        style::paint_icon(ui, icons::X, x, 16.0, Color32::WHITE);
        // A click beside the picture closes it, not the end of a drag.
        let beside = back.clicked() && pointer.is_some_and(|p| !rect.contains(p));
        if xr.clicked() || beside {
            close(ctx);
        } else {
            ctx.data_mut(|d| d.insert_temp(id(), Some(open)));
        }
    });
}

fn caption_part(caption: &str) -> String {
    if caption.is_empty() { String::new() } else { format!("{caption} · ") }
}
