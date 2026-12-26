//! The user's messages of a conversation, at its right: evenly spaced dashes beside the scroll bar, there when it is.
//! Pointed at, they open into the list of these messages; a click on one goes to it.

use super::{menu, motion, style};
use eframe::egui;
use std::time::Duration;

/// From one dash to the next.
const STEP: f32 = 9.0;
/// Dashes at most: past that, each one stands for several messages.
const MOST: usize = 24;
/// The dashes' right end, from the conversation's: clear of the scroll bar, even widened.
const INSET: f32 = 10.0;
const DASH: f32 = 9.0;
/// How much further left the current message's dash goes: still short of the text, 24 points in.
const LONGER: f32 = 2.0;
const ROW: f32 = 26.0;
const PAD: f32 = 5.0;
const WIDTH: f32 = 260.0;
/// The pointer rests on the dashes this long before they open: on its way to the scroll bar, it opens nothing.
const COMES: f64 = 0.15;
/// How long the list stays once the pointer has left it.
const GOES: f64 = 0.3;
/// In a view lower than this there is no room for a list.
const LEAST: f32 = 90.0;

#[derive(Clone, Copy, Default)]
struct List {
    /// Since when the pointer is on the dashes.
    since: Option<f64>,
    /// Where the list shows, when it does.
    open: Option<egui::Rect>,
    /// When the pointer was last on it.
    left: f64,
    /// The frame it was last kept on: another conversation shown since, the pointer starts over.
    frame: u64,
}

/// Over the conversation in `view`: `count` messages, the reader at `current`, the dashes as visible as the scroll bar
/// (`shown`, 0 to 1). `title` gives a message's words. Returns the one clicked.
pub fn show(
    ui: &egui::Ui,
    id: egui::Id,
    view: egui::Rect,
    shown: f32,
    count: usize,
    current: usize,
    title: impl Fn(usize) -> String,
) -> Option<usize> {
    let ctx = ui.ctx();
    let frame = ctx.cumulative_frame_nr();
    let kept: Option<List> = ctx.data(|d| d.get_temp(id));
    let mut list = kept.filter(|l| l.frame + 1 >= frame).unwrap_or_default();
    if count < 2 || view.height() < LEAST || shown <= 0.0 && list.open.is_none() {
        ctx.data_mut(|d| d.remove::<List>(id));
        return None;
    }
    let dashes = count.min(MOST).min(((view.height() - 32.0) / STEP) as usize);
    let right = view.right() - INSET;
    let tall = dashes as f32 * STEP;
    let column = egui::Rect::from_x_y_ranges(right - DASH - LONGER..=right, view.center().y - tall / 2.0..=view.center().y + tall / 2.0);

    // Scrolling or dragging, the pointer rests there by chance: a list would take the wheel from the conversation.
    let (now, pointer, busy, pressed) = ctx.input(|i| {
        let busy = i.pointer.any_down() || i.smooth_scroll_delta() != egui::Vec2::ZERO;
        (i.time, i.pointer.hover_pos(), busy, i.pointer.any_pressed())
    });
    let soon = |secs: f64| ctx.request_repaint_after(Duration::from_secs_f64(secs.max(0.0) + 0.01));
    let was_open = list.open.is_some();
    if let Some(rect) = list.open {
        // Not past its right: the scroll bar is there.
        if pointer.is_some_and(|p| rect.expand(8.0).with_max_x(right).contains(p)) {
            list.left = now;
        } else if pressed || now - list.left >= GOES {
            list = List::default();
        } else {
            soon(GOES - (now - list.left));
        }
    } else if !busy && ui.interact(column.expand2(egui::vec2(0.0, 6.0)), id, egui::Sense::hover()).contains_pointer() {
        let since = *list.since.get_or_insert(now);
        if now - since >= COMES {
            let size = egui::vec2(WIDTH.min(view.width() - 16.0), (count as f32 * ROW + 2.0 * PAD).min(420.0).min(view.height() - 16.0));
            list.open = Some(egui::Align2::RIGHT_CENTER.align_size_within_rect(size, view.with_max_x(right)));
            list.left = now;
        } else {
            soon(COMES - (now - since));
        }
    } else {
        list.since = None;
    }

    // The dashes give way to the list, and come back as it goes.
    let k = motion::glide(ctx, id.with("opens"), if list.open.is_some() { 1.0 } else { 0.0 }, motion::SHOW);
    let t = style::theme(ui);
    for dash in 0..dashes {
        let lit = motion::glide(ctx, id.with(dash), if dash == current * dashes / count { 1.0 } else { 0.0 }, motion::QUICK);
        let y = column.top() + (dash as f32 + 0.5) * STEP;
        let line = egui::Rect::from_x_y_ranges(right - DASH - LONGER * lit..=right, y - 0.75..=y + 0.75);
        let ink = t.fg.gamma_multiply((0.3 + 0.7 * lit) * shown * (1.0 - k));
        ui.painter().with_clip_rect(view).rect_filled(line, 1, ink);
    }

    let mut clicked = None;
    if let Some(rect) = list.open {
        let area = egui::Area::new(id.with("list"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min + egui::vec2(8.0 * (1.0 - k), 0.0))
            .constrain(false);
        let out = area.show(ctx, |ui| {
            // The frame's edge is a point wide, inside `rect`.
            style::floating(ctx).inner_margin(PAD - 1.0).show(ui, |ui| {
                let inner = rect.size() - egui::Vec2::splat(2.0 * PAD);
                // Its height too: egui would hold the list to the one it had before, with fewer messages.
                ui.set_width(inner.x);
                ui.set_height(inner.y);
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut scroll = egui::ScrollArea::vertical().max_height(inner.y);
                if !was_open {
                    // It opens on the message being read.
                    scroll = scroll.vertical_scroll_offset(((current as f32 + 0.5) * ROW - inner.y / 2.0).max(0.0));
                }
                let mark = style::paint_mark(ui);
                let out = scroll.show_rows(ui, ROW, count, |ui, rows| {
                    for i in rows {
                        if row(ui, &title(i), i == current) {
                            clicked = Some(i);
                        }
                    }
                });
                style::fade_scrolled(ui, mark, &out, style::EDGE_FADE);
                style::scroll_rail(ui, &out, [false, true]);
            });
        });
        motion::leaves(ctx, out.response.layer_id);
    }
    ctx.data_mut(|d| d.insert_temp(id, List { frame, ..list }));
    clicked
}

fn row(ui: &mut egui::Ui, title: &str, current: bool) -> bool {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, current, title));
    let lit = style::hover_fade(ui, &r, r.hovered());
    let ground = if current { 0.08 } else { 0.0 } + 0.06 * lit;
    ui.painter().rect_filled(rect, menu::inner_radius(style::radius(ui), PAD as u8), t.wash(ground));
    style::focus_ring(ui, &r, rect);
    let ink = if current { t.fg } else { style::mix(t.dim, t.fg, lit) };
    let words = style::faded(ui, title, egui::TextStyle::Body.resolve(ui.style()), ink, rect.width() - 18.0);
    ui.painter().galley(egui::pos2(rect.left() + 9.0, rect.center().y - words.size().y / 2.0), words, ink);
    r.clicked()
}
