//! Pier's look: a soft gradient behind everything, a thin rail of icons, cards with a
//! hairline, tints instead of frames, one corner radius, Segoe UI and Cascadia Mono, Lucide icons. Every screen draws
//! with egui's own widgets plus the few helpers here (icons, switch, dropdown, search field).

mod backdrop;
mod fonts;
mod marks;
mod theme;
mod tip;

pub use backdrop::{backdrop, gradient_mesh, paint_background, white_noise};
pub use fonts::{bold, fonts, fonts_set, installed_fonts, set_fonts};
#[cfg(test)]
pub use marks::ink_middle;
pub use marks::{PROJECT_COLORS, PROJECT_ICONS, paint_folder_mark, paint_project_mark, paint_project_mark_as};
pub use theme::{
    LOOKS, Theme, change_settings, code, ink_on, mix, picture_has_accent, project_tone, readable_on, set_picture, theme, tick, tint_words,
    to_hsl,
};
pub use tip::{Tip, floating};

use super::icons;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, TextStyle};
use pier::settings::Settings;
use std::sync::Arc;
use theme::apply_settings;

/// Pier's spacing scale, in points (zoomed with the text size): what a new gap or padding takes. Older literals between
/// two steps are still around.
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 6.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 12.0;
    pub const XL: f32 = 16.0;
    pub const XXL: f32 = 24.0;
    pub const XXXL: f32 = 32.0;
}

/// Pier's type scale, in points before the text size setting: what `apply` gives egui's text styles, and what a new
/// `FontId` takes.
pub mod text {
    pub const SMALL: f32 = 12.0;
    pub const CODE: f32 = 13.0;
    pub const BODY: f32 = 14.0;
    /// The palette's field, Markdown's second-level headings.
    pub const LARGE: f32 = 16.0;
    pub const TITLE: f32 = 20.0;
}

/// A control's height (buttons, icon buttons, chips, tabs, fields); rows of a list are taller.
pub const CONTROL_H: f32 = 28.0;

/// Sets Pier's look on `ctx`, for both themes, and what the settings choose: theme, text size, corners.
pub fn apply(ctx: &egui::Context, settings: &Settings) {
    egui_extras::install_image_loaders(ctx);
    // Tried before egui's: Pier's icons, drawn for their size.
    if !ctx.is_loader_installed("pier::icons::Loader") {
        ctx.add_image_loader(std::sync::Arc::new(super::icons::Loader::default()));
    }
    ctx.add_plugin(super::markdown::CleanCopy);
    set_fonts(ctx, fonts(settings));
    apply_settings(ctx, settings);
    ctx.all_styles_mut(|s| {
        use egui::FontId;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(text::TITLE, bold())),
            (TextStyle::Body, FontId::proportional(text::BODY)),
            (TextStyle::Button, FontId::proportional(text::BODY)),
            (TextStyle::Small, FontId::proportional(text::SMALL)),
            (TextStyle::Monospace, FontId::monospace(text::CODE)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(space::M, space::S);
        s.spacing.button_padding = egui::vec2(space::L, space::S);
        s.spacing.interact_size.y = CONTROL_H;
        s.spacing.window_margin = egui::Margin::same(space::XL as i8);
        s.spacing.menu_margin = egui::Margin::same(space::XS as i8);
        s.spacing.menu_spacing = space::XXS;
        s.spacing.scroll = scroll_style();
        // Help comes a little sooner than egui's default; from one icon to the next it is already immediate.
        s.interaction.tooltip_delay = 0.4;
        // A list lands on the row the keys chose: gliding there, it runs behind them, Animations on or off.
        s.scroll_animation = egui::style::ScrollAnimation::none();
    });
}

/// egui's scroll bars, kept for the pointer (drag the handle, click the track) but drawn invisible: `scroll_rail`
/// draws Pier's over them.
fn scroll_style() -> egui::style::ScrollStyle {
    let mut s = egui::style::ScrollStyle::floating();
    s.bar_width = 10.0;
    s.floating_width = 10.0;
    s.floating_allocated_width = 0.0;
    s.handle_min_length = 32.0;
    s.bar_inner_margin = 2.0;
    s.bar_outer_margin = 0.0;
    s.dormant_background_opacity = 0.0;
    s.active_background_opacity = 0.0;
    s.interact_background_opacity = 0.0;
    s.dormant_handle_opacity = 0.0;
    s.active_handle_opacity = 0.0;
    s.interact_handle_opacity = 0.0;
    // A list sent to its end stops there: egui would spring it back and leave it drifting away.
    s.kinetic.rubber_band = false;
    s
}

/// `area` shown with Pier's scroll bar on the axes it scrolls (`[across, down]`); scrolling down, its content fades
/// out at an edge with more beyond instead of being cut.
pub fn scrolled<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    axes: [bool; 2],
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let mark = paint_mark(ui);
    let out = area.show(ui, add);
    if axes[1] {
        fade_scrolled(ui, mark, &out, EDGE_FADE);
    }
    scroll_rail(ui, &out, axes);
    out
}

/// How far content fades out at a scrolled edge with more beyond (points).
pub const EDGE_FADE: f32 = 24.0;

/// How long the rail stays after the content last moved (seconds).
const RAIL_LINGER: f64 = 0.9;

/// Pier's scroll bar over a scroll area that has just been shown, on the axes it scrolls (`[across, down]`): a slim
/// pill in the theme's accent, there only while you scroll or point at the area. Pointed at, it widens on a faint
/// track, and lights up fully while dragged. Returns how visible the vertical one is, 0 to 1.
pub fn scroll_rail<R>(ui: &egui::Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, axes: [bool; 2]) -> f32 {
    let mut visible = 0.0;
    let view = out.inner_rect;
    let t = theme(ui);
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let pointer = ctx.pointer_hover_pos();
    let down = ctx.input(|i| i.pointer.primary_down());
    // When the content last moved: the rail shows a while after.
    let moved_id = out.id.with("pier_rail_moved");
    let (last, at): (egui::Vec2, f64) = ctx.data(|d| d.get_temp(moved_id)).unwrap_or((out.state.clamped_offset(), f64::MIN));
    let at = if (last - out.state.clamped_offset()).length() > 0.5 { now } else { at };
    ctx.data_mut(|d| d.insert_temp(moved_id, (out.state.clamped_offset(), at)));
    let recent = now - at < RAIL_LINGER;
    if recent {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(RAIL_LINGER));
    }
    for d in 0..2 {
        let (content, size) = (out.content_size[d], out.inner_rect.size()[d]);
        if !axes[d] || content <= size + 1.0 {
            continue;
        }
        // The track, along the area's far edge, short of its ends.
        let along = if d == 1 { view.y_range() } else { view.x_range() };
        let track = egui::Rangef::new(along.min + 4.0, along.max - 4.0);
        let near = |p: egui::Pos2| view.contains(p) && if d == 1 { p.x > view.right() - 14.0 } else { p.y > view.bottom() - 14.0 };
        let on_bar = pointer.is_some_and(near);
        let over = pointer.is_some_and(|p| view.contains(p));
        let id = out.id.with(("pier_rail", d));
        let wide = super::motion::glide(ctx, id.with("wide"), if on_bar { 1.0 } else { 0.0 }, super::motion::QUICK);
        let target = if on_bar {
            1.0
        } else if recent {
            0.8
        } else if over {
            0.45
        } else {
            0.0
        };
        let shown = super::motion::glide(ctx, id.with("shown"), target, super::motion::SHOW);
        if shown <= 0.0 {
            continue;
        }
        if d == 1 {
            visible = shown;
        }
        let len = (track.span() * size / content).clamp(32.0_f32.min(track.span()), track.span());
        let max = (content - size).max(1.0);
        let start = track.min + (track.span() - len) * (out.state.clamped_offset()[d] / max).clamp(0.0, 1.0);
        let width = 3.0 + 3.0 * wide;
        // Close against the area's edge.
        let edge = 1.0 + width / 2.0;
        let rect = |from: f32, to: f32| {
            if d == 1 {
                egui::Rect::from_x_y_ranges(view.right() - edge - width / 2.0..=view.right() - edge + width / 2.0, from..=to)
            } else {
                egui::Rect::from_x_y_ranges(from..=to, view.bottom() - edge - width / 2.0..=view.bottom() - edge + width / 2.0)
            }
        };
        let painter = ui.painter().with_clip_rect(view);
        if wide > 0.0 {
            painter.rect_filled(rect(track.min, track.max), CornerRadius::same(4), t.wash(0.06 * wide * shown));
        }
        let dragging = down && on_bar;
        let color = mix(mix(t.dim, t.accent, 0.55), t.accent, if dragging { 1.0 } else { wide });
        painter.rect_filled(rect(start, start + len), CornerRadius::same(4), color.gamma_multiply(shown));
    }
    visible
}

/// A message on a band of its colour (`t.yellow` a warning, `t.red` an error): the alert icon, the words, then
/// `actions` (buttons) at the right. Every warning and error in Pier looks the same this way.
pub fn notice<R>(ui: &mut egui::Ui, color: Color32, text: &str, actions: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let t = theme(ui);
    egui::Frame::new()
        .fill(t.tint(color, 0.12))
        .stroke(Stroke::new(1.0, t.tint(color, 0.28)))
        .corner_radius(radius(ui))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(28.0);
                // A success says so by its icon too, not by its green alone.
                let icon = if color == t.green { icons::CHECK } else { icons::CIRCLE_ALERT };
                ui.add(image(icon, 16.0).tint(color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let r = actions(ui);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(text).color(t.fg)).wrap());
                    });
                    r
                })
                .inner
            })
            .inner
        })
        .inner
}

/// A hairline down the right of `rect` (a column: the rail, the settings menu).
pub fn hairline_right(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, theme(ui).line));
}

/// A panel's frame: nothing drawn, the gradient shows through.
pub fn clear(margin: impl Into<egui::Margin>) -> egui::Frame {
    egui::Frame::NONE.inner_margin(margin)
}

/// A card: the composer, a settings group, a section of the right column.
pub fn card(ui: &egui::Ui) -> egui::Frame {
    let t = theme(ui);
    egui::Frame::new().fill(t.card).stroke(Stroke::new(1.0, t.line)).corner_radius(radius(ui)).inner_margin(16)
}

/// `body` in the conversation's column: as wide as the reading column at most, centred in what is left.
pub fn in_column<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let room = ui.available_width();
    let width = room.min(super::transcript_view::COLUMN);
    let rect = egui::Rect::from_min_size(egui::pos2(ui.cursor().left() + (room - width) / 2.0, ui.cursor().top()), egui::vec2(width, 0.0));
    let child = ui.scope_builder(egui::UiBuilder::new().max_rect(rect.with_max_y(ui.max_rect().bottom())), |ui| {
        ui.set_width(width);
        body(ui)
    });
    child.inner
}

/// The Corners setting's radius.
pub fn radius(ui: &egui::Ui) -> u8 {
    ui.visuals().widgets.noninteractive.corner_radius.nw
}

/// The main button of a place: Start, Allow.
/// Add it right away: its hover is read from the widget that takes the next id.
pub fn primary(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    let t = theme(ui);
    // A set fill replaces egui's hover and press: they are mixed into it here instead.
    let (lit, pressed) = next_lit(ui);
    let fill = mix(mix(t.primary, t.accent, 0.22 * lit), t.bg, 0.18 * pressed);
    egui::Button::new(RichText::new(text).color(t.primary_fg)).fill(fill)
}

/// How lit (hover, faded in) and pressed the widget about to be added is, from its response on the last frame: for
/// buttons given a fill, which egui then draws the same in every state.
pub fn next_lit(ui: &egui::Ui) -> (f32, f32) {
    let id = ui.next_auto_id();
    let r = ui.ctx().read_response(id);
    let hovered = r.as_ref().is_some_and(|r| r.hovered() && r.enabled());
    let pressed = r.as_ref().is_some_and(|r| r.is_pointer_button_down_on() && r.enabled());
    let lit = super::motion::hover(ui.ctx(), id.with("pier_lit"), hovered);
    (lit, super::motion::pressed(ui.ctx(), id.with("pier_pressed"), pressed))
}

/// A plain button whose hover and press fade as the main one's do. Add it right away, as `primary`.
pub fn button<'a>(ui: &egui::Ui, text: impl egui::IntoAtoms<'a>) -> egui::Button<'a> {
    let w = &ui.visuals().widgets;
    let (rest, hovered, held) = (w.inactive.weak_bg_fill, w.hovered.weak_bg_fill, w.active.weak_bg_fill);
    let (lit, pressed) = next_lit(ui);
    egui::Button::new(text).fill(rest.lerp_to_gamma(hovered, lit).lerp_to_gamma(held, pressed))
}

/// The red button of what is taken away: Delete, Remove. Add it right away, as `primary`.
pub fn danger(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    let (lit, pressed) = next_lit(ui);
    let fill = mix(mix(theme(ui).red, Color32::WHITE, 0.14 * lit), Color32::BLACK, 0.15 * pressed);
    egui::Button::new(RichText::new(text).color(ink_on(fill))).fill(fill)
}

/// A question over the window: its title, what to know, then its buttons from the right, each of which sets the answer.
/// Escape or a click outside answers `cancel`.
pub fn ask<T>(
    ui: &egui::Ui,
    id: egui::Id,
    title: String,
    body: impl FnOnce(&mut egui::Ui),
    buttons: impl FnOnce(&mut egui::Ui, &mut Option<T>),
    cancel: T,
) -> Option<T> {
    let t = theme(ui);
    let frame = egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(radius(ui)).inner_margin(20);
    let mut answer = None;
    let modal = super::motion::dialog(ui.ctx(), id, None, frame, |ui| {
        ui.set_width(380.0);
        ui.label(strong(title));
        ui.add_space(6.0);
        body(ui);
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| buttons(ui, &mut answer));
    });
    answer.or(modal.should_close().then_some(cancel))
}

/// For a test that draws a part of the window: Pier's look and fonts are there from the second frame on.
#[cfg(test)]
pub fn fonts_ready(ui: &egui::Ui) -> bool {
    let first = ui.ctx().cumulative_frame_nr() == 0;
    if first {
        apply(ui.ctx(), &Settings::default());
        ui.ctx().request_repaint();
    }
    !first
}

/// A title in semibold.
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold())
}

/// An icon, sized; tint it with `.tint(color)`.
pub fn image(icon: icons::Icon, size: f32) -> egui::Image<'static> {
    egui::Image::from_bytes(icon.0, icon.1).fit_to_exact_size(egui::vec2(size, size))
}

/// Paints an icon centered in `rect`.
pub fn paint_icon(ui: &egui::Ui, icon: icons::Icon, rect: egui::Rect, size: f32, color: Color32) {
    image(icon, size).tint(color).paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(size, size)));
}

/// Pi at work: an arc going round a faint ring in `rect`, drawn as lines (sharp at any size and scale) and at the
/// screen's own rate, so it turns smoothly. Its length breathes as it goes, so it reads as alive rather than as a
/// turning picture. Still, a quarter arc, when Animations are off.
pub fn spinner(ui: &egui::Ui, rect: egui::Rect, size: f32, color: Color32) {
    use std::f32::consts::TAU;
    let (start, sweep) = if super::motion::reduced() {
        (-TAU / 4.0, TAU / 4.0)
    } else {
        super::motion::keep_moving(ui.ctx());
        let t = ui.input(|i| i.time) as f32;
        // A turn in 0.9 s, the arc between a tenth and nearly three quarters of the ring every 1.6 s.
        let breath = 0.5 - 0.5 * (t * TAU / 1.6).cos();
        let sweep = TAU * (0.1 + 0.6 * breath);
        (t * TAU / 0.9 + 0.5 * TAU * breath - TAU / 4.0, sweep)
    };
    let ppp = ui.ctx().pixels_per_point();
    let width = ((size / 8.0) * ppp).round().max(1.5) / ppp;
    let radius = size / 2.0 - width / 2.0 - 0.5;
    let center = rect.center();
    let painter = ui.painter();
    painter.circle_stroke(center, radius, egui::Stroke::new(width, color.gamma_multiply(0.18)));
    let steps = ((sweep * radius * ppp) / 1.5).ceil().clamp(8.0, 96.0) as usize;
    let points: Vec<egui::Pos2> =
        (0..=steps).map(|k| center + radius * egui::Vec2::angled(start + sweep * k as f32 / steps as f32)).collect();
    painter.add(egui::Shape::line(points.clone(), egui::Stroke::new(width, color)));
    // Round ends.
    for p in [points[0], points[points.len() - 1]] {
        painter.circle_filled(p, width / 2.0, color);
    }
}

/// The heading over a part of a page, small and dim; `after`: something is above it.
pub fn section(ui: &mut egui::Ui, title: &str, after: bool) {
    if after {
        ui.add_space(26.0);
    }
    if !title.is_empty() {
        ui.label(RichText::new(title).small().weak());
        ui.add_space(2.0);
    }
}

/// A setting's name, and under it a line on it when its name is not enough.
pub fn named(ui: &mut egui::Ui, title: &str, help: &str) {
    ui.add_space(7.0);
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.add(egui::Label::new(title).wrap());
    if !help.is_empty() {
        ui.add(egui::Label::new(RichText::new(help).small().weak()).wrap());
    }
    ui.add_space(7.0);
}

/// A setting's row: `text` on the left, its `control` on the right, under the text where there is no room beside it.
/// `keep`: the room kept for the control at least on a wide page, so a card's texts end at one place. `id`: the row's
/// own, for the control's width and the text's height (as last frame), the text level with its control.
pub fn setting_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    height: f32,
    keep: f32,
    text: impl FnOnce(&mut egui::Ui),
    control: impl FnOnce(&mut egui::Ui),
) {
    const LEAST: f32 = 160.0;
    // Not on a narrow page: the text would wrap beside empty space.
    let keep = if ui.available_width() - keep < 2.0 * LEAST { 0.0 } else { keep };
    let (width, tall) = ui.data(|d| d.get_temp::<(f32, f32)>(id)).unwrap_or((0.0, height));
    let beside = ui.available_width() - width - 32.0;
    let right = egui::Layout::right_to_left(egui::Align::Center);
    let drawn = if beside < LEAST {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            text(ui);
            let line = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), CONTROL_H));
            let mut under = ui.new_child(egui::UiBuilder::new().max_rect(line).layout(right));
            control(&mut under);
            let drawn = under.min_rect();
            // Never wider than the page, whatever the control holds: the rows after it would start further left.
            ui.advance_cursor_after_rect(egui::Rect::from_x_y_ranges(line.x_range(), drawn.y_range()));
            ui.add_space(12.0);
            (drawn.width(), tall)
        })
        .inner
    } else {
        ui.horizontal(|ui| {
            ui.set_min_height(height);
            let room = (ui.available_width() - (width + 32.0).max(keep)).max(LEAST.min(beside));
            let tall = ui.vertical(|ui| {
                ui.set_width(room);
                ui.add_space(((height - tall) / 2.0).max(0.0));
                ui.scope(text).response.rect.height()
            });
            (ui.with_layout(right, control).response.rect.width(), tall.inner)
        })
        .inner
    };
    if (drawn.0 - width).abs() > 0.5 || (drawn.1 - tall).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, drawn));
        ui.ctx().request_repaint();
    }
}

/// A label cut short (its words under the pointer) so that `keep` points of the row are left after it.
pub fn cut_before(ui: &mut egui::Ui, keep: f32, label: egui::Label) -> egui::Response {
    let room = (ui.available_width() - keep).max(40.0);
    ui.scope(|ui| {
        ui.set_max_width(room);
        ui.add(label.truncate())
    })
    .inner
}

/// A row `height` tall: `right` at its end, then `left` in the room that leaves, its texts cut short. The other way
/// around, a narrow window drew the end over the start.
pub fn sides<L>(
    ui: &mut egui::Ui,
    height: f32,
    left: impl FnOnce(&mut egui::Ui) -> L,
    right: impl FnOnce(&mut egui::Ui),
) -> egui::InnerResponse<L> {
    ui.scope(|ui| egui::Sides::new().height(height).shrink_left().truncate().show(ui, left, right).0)
}

/// How far down a galley its first line's baseline is.
pub fn baseline(g: &egui::Galley) -> f32 {
    g.rows.first().and_then(|r| r.glyphs.first().map(|glyph| r.pos.y + glyph.pos.y)).unwrap_or(g.size().y)
}

/// `spinner` as a widget of its own, `size` square.
pub fn spinning(ui: &mut egui::Ui, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    spinner(ui, rect, size, color);
    response
}

/// A square icon button (28 px, a 16 px icon), quiet until hovered; `on` keeps it lit (a chosen view).
pub fn icon_button(ui: &mut egui::Ui, icon: icons::Icon, hint: &str, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    icon_button_in(ui, rect, response, icon, hint, on)
}

/// An icon button's look, at rest, that takes no pointer: where a button would light up under a pointer that has
/// not moved toward it.
pub fn icon_still(ui: &mut egui::Ui, icon: icons::Icon) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
    let t = theme(ui);
    paint_icon(ui, icon, rect, 16.0, t.dim);
}

/// As `icon_button`, in `rect`, already sensed (`response`): a button that reaches past its row's edge, as Copy
/// under an answer does to line its icon up with the text, without moving the row.
pub fn icon_button_in(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: egui::Response,
    icon: icons::Icon,
    hint: &str,
    on: bool,
) -> egui::Response {
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hint));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    if ui.is_rect_visible(rect) {
        let t = theme(ui);
        let lit = hover_fade(ui, &response, enabled && response.hovered());
        let held = super::motion::pressed(ui.ctx(), response.id.with("pier_pressed"), enabled && response.is_pointer_button_down_on());
        if lit > 0.0 {
            ui.painter().rect_filled(rect, radius(ui), t.wash(0.08 * lit + 0.05 * held));
        }
        let on = super::motion::toggle(ui.ctx(), response.id.with("pier_on"), on, super::motion::QUICK);
        let color = if enabled { mix(t.dim, t.fg, lit.max(on)) } else { t.tint(t.dim, 0.5) };
        paint_icon(ui, icon, rect, 16.0, color);
        focus_ring(ui, &response, rect);
    }
    response.tip(hint)
}

/// Where Tab is, for the keyboard: a ring around a hand-drawn control that has the focus. The mouse never gives these
/// the focus, so nothing changes for a click. Readable (4.5:1) on the background, whatever the theme's accent.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) {
    if response.has_focus() {
        let t = theme(ui);
        let ring = readable_on(t.accent, t.fg, &[t.bg, t.card]);
        ui.painter().rect_stroke(rect, radius(ui), Stroke::new(1.5, ring), egui::StrokeKind::Inside);
    }
}

/// At the end of each frame: the field with the keyboard and whether a menu is open. egui takes the focus off a field
/// and closes a menu on Escape before Pier sees the key, so asking then says "nothing".
pub fn remember_keys(ctx: &egui::Context) {
    let kept = (ctx.memory(|m| m.focused()), egui::Popup::is_any_open(ctx));
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("keys before"), kept));
}

/// The field that had the keyboard when this frame's keys were pressed, and whether a menu was open.
pub fn keys_before(ctx: &egui::Context) -> (Option<egui::Id>, bool) {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with("keys before"))).unwrap_or_default()
}

/// Escape pressed for what is under it: no field nor menu had it.
pub fn escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape)) && keys_before(ctx) == (None, false)
}

/// Whether a question, the search or a picture is over the window: the keys are for it, not for what is under.
pub fn covered(ctx: &egui::Context) -> bool {
    super::viewer::is_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some())
}

/// How lit a control is under the pointer, 0 to 1: a hover's tint fades in, and out a little slower.
pub fn hover_fade(ui: &egui::Ui, response: &egui::Response, on: bool) -> f32 {
    super::motion::hover(ui.ctx(), response.id.with("pier_hover"), on)
}

/// A count drawn on an icon's corner (the waiting approvals on the rail).
pub fn badge(ui: &egui::Ui, rect: egui::Rect, count: usize) {
    if count == 0 {
        return;
    }
    let t = theme(ui);
    let text = if count > 9 { "9+".to_owned() } else { count.to_string() };
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::new(10.0, bold()), t.bg);
    let size = egui::vec2((galley.size().x + 6.0).max(14.0), 14.0);
    let spot = egui::Rect::from_min_size(egui::pos2(rect.right() - size.x + 2.0, rect.top() + 1.0), size);
    ui.painter().rect_filled(spot, 2, t.fg);
    ui.painter().galley(spot.center() - galley.size() / 2.0, galley, t.bg);
}

/// Quiet controls for a row of small pickers (the composer's model, thinking, mode): text only until hovered.
pub fn quiet(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke.color = v.weak_text_color();
    ui.spacing_mut().button_padding = egui::vec2(8.0, 4.0);
}

/// A picker's label with its chevron: what menus and dropdowns show.
pub fn picked(text: impl Into<egui::WidgetText>, ui: &egui::Ui) -> (egui::WidgetText, egui::Image<'static>) {
    (text.into(), image(icons::CARET_DOWN, 10.0).tint(theme(ui).dim))
}

/// A dropdown: the current choice and a chevron, a ground only under the pointer or while its menu (`menu::choose`) is
/// open. `art` draws a picture of each option before its name. Returns the option the menu is on while it is open.
pub fn dropdown<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    art: Option<super::menu::ArtOf<T>>,
) -> Option<T> {
    let current = options.iter().find(|(v, _)| v == value).map_or("", |(_, l)| *l);
    let now = *value;
    let button = value_button(ui, current, art.map(|art| move |ui: &egui::Ui, rect| art(ui, rect, now)));
    super::menu::choose(ui, button, value, options, &[], art)
}

/// A dropdown's button: `text` and a chevron that turns over while its menu is open.
pub fn value_button(ui: &mut egui::Ui, text: &str, art: Option<impl Fn(&egui::Ui, egui::Rect)>) -> egui::Response {
    const PAD: f32 = 9.0;
    let t = theme(ui);
    let lead = if art.is_some() { super::menu::ART.x + 9.0 } else { 0.0 };
    let font = TextStyle::Button.resolve(ui.style());
    let room = (ui.available_width() - 2.0 * PAD - lead - 20.0).max(40.0);
    let label = faded(ui, text, font, t.fg, room);
    let width = label.size().x.min(room);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(2.0 * PAD + lead + width + 20.0, 28.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, text));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    let lit = hover_fade(ui, &r, enabled && (r.hovered() || open));
    ui.painter().rect_filled(rect, radius(ui), t.wash(0.07 * lit));
    if let Some(art) = art {
        art(ui, egui::Rect::from_min_size(egui::pos2(rect.left() + PAD, rect.center().y - super::menu::ART.y / 2.0), super::menu::ART));
    }
    ui.painter().galley(egui::pos2(rect.left() + PAD + lead, rect.center().y - label.size().y / 2.0), label, t.fg);
    let spot = egui::Rect::from_center_size(egui::pos2(rect.right() - PAD - 6.0, rect.center().y), egui::vec2(12.0, 12.0));
    turned_chevron(ui, r.id, 12.0).tint(mix(t.dim, t.fg, lit)).paint_at(ui, spot);
    focus_ring(ui, &r, rect);
    r
}

/// The chevron of the button with id `id`: it turns over while that button's menu is open.
pub fn turned_chevron(ui: &egui::Ui, id: egui::Id, size: f32) -> egui::Image<'static> {
    let open = egui::Popup::is_id_open(ui.ctx(), id.with("popup"));
    let turn = super::motion::toggle(ui.ctx(), id.with("pier_chevron"), open, super::motion::SHOW);
    let chevron = image(icons::CHEVRON_DOWN, size);
    if turn > 0.0 { chevron.rotate(turn * std::f32::consts::PI, egui::Vec2::splat(0.5)) } else { chevron }
}

/// A slider: a thin line, the part up to the value lit, a round knob; arrows move it by one.
/// The knob grows under the pointer and more while held, with a halo; its value is at the right.
pub fn slider(ui: &mut egui::Ui, value: &mut u8, range: std::ops::RangeInclusive<u8>, name: &str) -> egui::Response {
    const NUMBER: f32 = 44.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(170.0 + NUMBER, 28.0), egui::Sense::click_and_drag());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    let track = rect.with_max_x(rect.right() - NUMBER).shrink2(egui::vec2(8.0, 0.0));
    let before = *value;
    if let Some(pointer) = response.interact_pointer_pos() {
        let at = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        *value = (low + at * (high - low)).round() as u8;
    }
    if response.has_focus() {
        // The arrows are the slider's: egui would also move the focus to the next control.
        let arrows = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let step = ui.input(|i| i32::from(i.key_pressed(egui::Key::ArrowRight)) - i32::from(i.key_pressed(egui::Key::ArrowLeft)));
        *value = (i32::from(*value) + step).clamp(i32::from(*range.start()), i32::from(*range.end())) as u8;
    }
    if *value != before {
        response.mark_changed();
    }
    let shown = f64::from(*value);
    response.widget_info(|| egui::WidgetInfo::slider(true, shown, name));
    let t = theme(ui);
    let ctx = ui.ctx().clone();
    let held = response.dragged() || response.is_pointer_button_down_on();
    // Under the hand the knob follows it; a click or an arrow sends it there. Measured from the track, so a
    // scrolled page does not drag it behind.
    let along = (f32::from(*value) - low) / (high - low) * track.width();
    if held {
        super::motion::place(&ctx, response.id.with("pier_knob_x"), along);
    }
    let along = super::motion::glide(&ctx, response.id.with("pier_knob_x"), along, super::motion::QUICK);
    let x = track.left() + along;
    let y = rect.center().y;
    let painter = ui.painter();
    painter.line_segment([egui::pos2(track.left(), y), egui::pos2(track.right(), y)], Stroke::new(2.0, t.tint(t.fg, 0.18)));
    painter.line_segment([egui::pos2(track.left(), y), egui::pos2(x, y)], Stroke::new(2.0, t.tint(t.fg, 0.55)));
    let size = if held {
        9.0
    } else if response.hovered() || response.has_focus() {
        8.0
    } else {
        7.0
    };
    let knob = super::motion::glide(&ctx, response.id.with("pier_knob"), size, super::motion::QUICK);
    let halo = super::motion::toggle(&ctx, response.id.with("pier_halo"), held, super::motion::QUICK);
    if halo > 0.0 {
        painter.circle_filled(egui::pos2(x, y), knob + 5.0 * halo, t.accent.gamma_multiply(0.25 * halo));
    }
    painter.circle_filled(egui::pos2(x, y), knob, t.fg);
    let font = TextStyle::Small.resolve(ui.style());
    painter.text(egui::pos2(rect.right(), y), egui::Align2::RIGHT_CENTER, format!("{value} %"), font, t.dim);
    response
}

/// A search field: a grey ground with a magnifier, and `/` drawn as its key when `key` is true.
pub fn search(ui: &mut egui::Ui, text: &mut String, hint: &str, id: egui::Id, key: bool) -> egui::Response {
    let t = theme(ui);
    let width = ui.available_width();
    let frame = egui::Frame::new().fill(t.wash(0.06)).corner_radius(radius(ui)).inner_margin(egui::Margin::symmetric(8, 2));
    frame
        .show(ui, |ui| {
            ui.set_width(width - 16.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(image(icons::SEARCH, 14.0).tint(t.dim));
                let room = ui.available_width() - if key { 22.0 } else { 0.0 };
                let edit = ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id)
                        .hint_text(hint)
                        .frame(egui::Frame::NONE)
                        .desired_width(room)
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(egui::Margin::symmetric(0, 5)),
                );
                if key {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_stroke(rect, 3, Stroke::new(1.0, t.tint(t.fg, 0.25)), egui::StrokeKind::Inside);
                    // Drawn, not typed: a glyph sits on its font's baseline, off the box's centre.
                    let c = rect.center();
                    ui.painter().line_segment([c + egui::vec2(2.0, -4.0), c + egui::vec2(-2.0, 4.0)], Stroke::new(1.2, t.dim));
                }
                edit
            })
            .inner
        })
        .inner
}

/// How wide `segmented` is on one line.
pub fn segmented_width<T>(ui: &egui::Ui, options: &[(T, &str)]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    options.iter().map(|(_, l)| ui.painter().layout_no_wrap((*l).to_owned(), font.clone(), Color32::WHITE).size().x + 26.0).sum()
}

/// A few options side by side, the chosen one on a grey ground that slides to a new choice.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> egui::Response {
    let t = theme(ui);
    let corner = radius(ui);
    // The chosen one's tint, painted once the options are placed: it slides to a new choice instead of jumping.
    let pill = ui.painter().add(egui::Shape::Noop);
    let id = ui.next_auto_id().with("pier_segmented");
    let ctx = ui.ctx().clone();
    // Two lines rather than past the edge (a setting's control goes under its text instead: `setting_row`).
    let wraps = !ui.layout().prefer_right_to_left() && segmented_width(ui, options) > ui.available_width();
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        ui.spacing_mut().button_padding = egui::vec2(12.0, 4.0);
        let w = &mut ui.visuals_mut().widgets;
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            state.corner_radius = CornerRadius::same(corner);
        }
        let mut order: Vec<_> = options.iter().collect();
        // A right-to-left row (a setting's control) lays out the last first.
        if ui.layout().prefer_right_to_left() {
            order.reverse();
        }
        let mut span = egui::Rect::NOTHING;
        let mut chosen = None;
        for (i, &&(v, label)) in order.iter().enumerate() {
            let on = *value == v;
            // The text brightens as its option is chosen, as the tint arrives.
            let lit = super::motion::toggle(&ctx, id.with(i), on, super::motion::SHOW);
            // An option not chosen brightens and takes a faint tint under the pointer.
            let (hover, _) = next_lit(ui);
            let text = RichText::new(label).color(mix(t.dim, t.fg, lit.max(0.7 * hover)));
            let fill = if on { Color32::TRANSPARENT } else { t.wash(0.06 * hover) };
            let r = ui.add(egui::Button::new(text).fill(fill).min_size(egui::vec2(0.0, 26.0)));
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
            focus_ring(ui, &r, r.rect);
            span = span.union(r.rect);
            if on {
                chosen = Some(r.rect);
            }
            if r.clicked() {
                *value = v;
            }
        }
        (span, chosen)
    };
    let row = if wraps { ui.horizontal_wrapped(row) } else { ui.horizontal(row) };
    let (span, chosen) = row.inner;
    if let Some(on) = chosen {
        // Measured from the row's start, so scrolling the page does not make it trail.
        let (left, right) = super::motion::stretch(&ctx, id, on.left() - span.left(), on.right() - span.left());
        let rect = egui::Rect::from_x_y_ranges(span.left() + left..=span.left() + right, on.y_range());
        ui.painter().set(pill, egui::Shape::rect_filled(rect, corner, t.wash(0.14)));
    }
    row.response
}

/// A yes / no switch: a grey track with a knob; on, the track takes the text's colour and the knob the background's. Held,
/// the knob reaches towards the other side. `name` is what screen readers say.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), value, name));
    if ui.is_rect_visible(rect) {
        let t = theme(ui);
        let ctx = ui.ctx();
        let how_on = super::motion::toggle(ctx, response.id, value, super::motion::SHOW);
        let held = super::motion::pressed(ctx, response.id.with("pier_pressed"), response.is_pointer_button_down_on());
        let hover = 0.08 * hover_fade(ui, &response, response.hovered());
        // On whole physical pixels, the knob as far from the top as from the bottom: at 125 % or 150 % the track fell
        // between pixels and the knob sat a pixel low.
        let ppp = ctx.pixels_per_point();
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ppp);
        let r = f32::from(radius(ui)).min(rect.height() / 2.0);
        ui.painter().rect_filled(rect, r, t.wash(egui::lerp(0.18..=0.72, how_on) + hover));
        let height = (rect.height() * ppp).round();
        let side = (height - 2.0 * ((height - 12.0 * ppp) / 2.0).round()) / ppp;
        let gap = (rect.height() - side) / 2.0;
        let wide = side + 4.0 * held;
        let left = egui::lerp((rect.left() + gap)..=(rect.right() - gap - wide), how_on);
        let knob = egui::Rect::from_min_size(egui::pos2(left, rect.top() + gap), egui::vec2(wide, side));
        // Between two rests it moves by less than a pixel at a time; at rest it is on whole ones.
        let knob = if how_on % 1.0 == 0.0 && held % 1.0 == 0.0 { egui::emath::GuiRounding::round_to_pixels(knob, ppp) } else { knob };
        ui.painter().rect_filled(knob, (r - gap).max(0.0), mix(t.dim, t.bg, how_on));
        focus_ring(ui, &response, rect.expand(2.0));
    }
    response
}

/// A hairline across the available width.
pub fn hairline(ui: &mut egui::Ui) {
    let t = theme(ui);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, t.line));
}

/// A hairline along the bottom of `rect` (a bar at the top: the head, the tabs).
pub fn hairline_under(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme(ui).line));
}

/// Once a frame: the smallest window, counted in points, so again once the text has another size (large texts need a
/// larger window). Not while maximized: Windows would be asked for a smaller window.
pub fn keep_min_size(ctx: &egui::Context) {
    let id = egui::Id::NULL.with("min size sent at");
    let zoom = ctx.zoom_factor();
    if ctx.data(|d| d.get_temp(id)) != Some(zoom) && !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        ctx.data_mut(|d| d.insert_temp(id, zoom));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(super::MIN_SIZE.into()));
    }
}

/// `text` on one line; past `width` it fades out (over any background) instead of ending in "…". Paint it clipped to
/// nothing: the glyphs past `width` are transparent.
pub fn faded(ui: &egui::Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    if galley.size().x <= width {
        return galley;
    }
    let fade = 28.0_f32.min(width / 2.0);
    let start = width - fade;
    for placed in &mut Arc::make_mut(&mut galley).rows {
        let x0 = placed.pos.x;
        for v in &mut Arc::make_mut(&mut placed.row).visuals.mesh.vertices {
            let f = (1.0 - (x0 + v.pos.x - start) / fade).clamp(0.0, 1.0);
            v.color = v.color.gamma_multiply(f);
        }
    }
    galley
}

/// A file's name or path, cut in its middle past `width`: two names often differ only at their end, "-v1.docx".
pub fn middle(ui: &egui::Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    let fits = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x <= width;
    if fits(text) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    // `n` characters kept: three in five at the end, where a version and a kind are.
    let cut = |n: usize| chars[..n * 2 / 5].iter().chain(&['…']).chain(&chars[chars.len() - (n - n * 2 / 5)..]).collect::<String>();
    let (mut kept, mut out) = (0, chars.len());
    while out - kept > 1 {
        let n = (kept + out) / 2;
        if fits(&cut(n)) { kept = n } else { out = n }
    }
    cut(kept)
}

/// `faded`, for a file's name: cut in its middle instead of fading at its end.
pub fn file_name(ui: &egui::Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    faded(ui, &middle(ui, text, &font, width), font, color, width)
}

/// A file's name or path as a label in the room there is; cut, it is whole in its tip and for a screen reader.
pub fn file_label(ui: &mut egui::Ui, text: &str, font: egui::FontId, color: Color32) {
    let cut = middle(ui, text, &font, ui.available_width() - 1.0);
    let whole = cut == text;
    let r = ui.add(egui::Label::new(RichText::new(cut).font(font).color(color)).truncate());
    if !whole {
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
        r.tip(text);
    }
}

/// Where a scroll area's content starts in its layer: pass it to `fade_scrolled` once the area is shown.
pub fn paint_mark(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).next_idx())
}

/// Fades a vertical scroll area's content out over `size` px at its top and bottom edges, where there is more beyond,
/// as `faded` does for a long title: by transparency, so the backdrop (a gradient) shows through instead of a band of
/// flat colour. `from` is `paint_mark` taken just before the area.
pub fn fade_scrolled<R>(ui: &egui::Ui, from: egui::layers::ShapeIdx, area: &egui::scroll_area::ScrollAreaOutput<R>, size: f32) {
    let rect = area.inner_rect;
    let hidden_below = (area.content_size.y - rect.height() - area.state.clamped_offset().y).max(0.0);
    // Each edge eases in over the first `size` px scrolled, so the first line is never faded at rest.
    let top = (area.state.clamped_offset().y / size).clamp(0.0, 1.0);
    let bottom = (hidden_below / size).clamp(0.0, 1.0);
    if top == 0.0 && bottom == 0.0 {
        return;
    }
    // The opacity as a function of y: 1 inside, down to 1 - strength at an edge; straight between these heights.
    let cuts = [rect.top(), rect.top() + size, rect.bottom() - size, rect.bottom()];
    let alpha = |y: f32| {
        let from_top = egui::remap_clamp(y, cuts[0]..=cuts[1], (1.0 - top)..=1.0);
        let from_bottom = egui::remap_clamp(y, cuts[2]..=cuts[3], 1.0..=(1.0 - bottom));
        from_top.min(from_bottom)
    };
    let ctx = ui.ctx();
    let pixels_per_point = ctx.pixels_per_point();
    let options = ctx.tessellation_options(|o| *o);
    let font_size = ctx.fonts(|f| f.font_image_size());
    ctx.graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        let end = list.next_idx().0;
        for i in from.0..end {
            list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                let bounds = clipped.shape.visual_bounding_rect();
                let near_edge = (top > 0.0 && bounds.top() < cuts[1]) || (bottom > 0.0 && bounds.bottom() > cuts[2]);
                if !near_edge || matches!(clipped.shape, egui::Shape::Noop | egui::Shape::Callback(_) | egui::Shape::Vec(_)) {
                    return;
                }
                let shape = std::mem::replace(&mut clipped.shape, egui::Shape::Noop);
                let mut mesh = egui::Mesh::default();
                let mut tessellator = egui::epaint::Tessellator::new(pixels_per_point, options, font_size, vec![]);
                // Only what shows: a file's text is one shape of thousands of lines, its hidden ones left out.
                tessellator.set_clip_rect(clipped.clip_rect);
                tessellator.tessellate_shape(shape, &mut mesh);
                // Cut the triangles where the opacity bends, so it is exact once set at the corners.
                for y in cuts {
                    mesh = cut_at(&mesh, y);
                }
                for v in &mut mesh.vertices {
                    v.color = v.color.gamma_multiply(alpha(v.pos.y));
                }
                clipped.shape = egui::Shape::mesh(mesh);
            });
        }
    });
}

/// `mesh` with every triangle that crosses the line at `y` split on it, the new corners interpolated.
fn cut_at(mesh: &egui::Mesh, y: f32) -> egui::Mesh {
    use egui::epaint::Vertex;
    let mix = |a: &Vertex, b: &Vertex| {
        let f = (y - a.pos.y) / (b.pos.y - a.pos.y);
        let c = |x: u8, z: u8| (f32::from(x) + (f32::from(z) - f32::from(x)) * f).round() as u8;
        let (ca, cb) = (a.color, b.color);
        Vertex {
            pos: egui::pos2(a.pos.x + (b.pos.x - a.pos.x) * f, y),
            uv: a.uv + (b.uv - a.uv) * f,
            color: Color32::from_rgba_premultiplied(c(ca.r(), cb.r()), c(ca.g(), cb.g()), c(ca.b(), cb.b()), c(ca.a(), cb.a())),
        }
    };
    let mut out = egui::Mesh { texture_id: mesh.texture_id, ..Default::default() };
    let push = |out: &mut egui::Mesh, tri: [Vertex; 3]| {
        let at = out.vertices.len() as u32;
        out.vertices.extend(tri);
        out.add_triangle(at, at + 1, at + 2);
    };
    for tri in mesh.indices.as_chunks::<3>().0 {
        let v = [mesh.vertices[tri[0] as usize], mesh.vertices[tri[1] as usize], mesh.vertices[tri[2] as usize]];
        let above: Vec<usize> = (0..3).filter(|&i| v[i].pos.y < y).collect();
        if above.is_empty() || above.len() == 3 {
            push(&mut out, v);
            continue;
        }
        // The corner alone on its side, then the other two in winding order.
        let lone = if above.len() == 1 { above[0] } else { (0..3).find(|i| !above.contains(i)).unwrap_or(0) };
        let (a, b, c) = (v[lone], v[(lone + 1) % 3], v[(lone + 2) % 3]);
        let (ab, ac) = (mix(&a, &b), mix(&a, &c));
        push(&mut out, [a, ab, ac]);
        push(&mut out, [ab, b, c]);
        push(&mut out, [ab, c, ac]);
    }
    out
}

/// A state as a chip (Failed, Blocked): the word on a tint of its colour, as tall as the word.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let t = theme(ui);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), TextStyle::Small.resolve(ui.style()), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + egui::vec2(12.0, 4.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, radius(ui).min(4), t.tint(color, 0.16));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Text an extension wrote (a notice, a status) as Pier shows it: without colour emoji, as Pier's icons are
/// monochrome, and with plain separators instead of em dashes.
pub fn plain(text: &str) -> String {
    let pictograph = |c: char| matches!(u32::from(c), 0x1F000..=0x1FAFF | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x200D | 0x20E3);
    let kept: String = text.chars().filter(|c| !pictograph(*c)).collect();
    let kept = kept.replace(" — ", ", ").replace('—', "-");
    kept.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_fades_out() {
        egui::__run_test_ui(|ui| {
            let g = faded(ui, &"a long title ".repeat(10), egui::FontId::proportional(14.0), Color32::WHITE, 60.0);
            let alphas: Vec<u8> = g.rows[0].row.visuals.mesh.vertices.iter().map(|v| v.color.a()).collect();
            assert_eq!(alphas[0], 255);
            assert_eq!(alphas.last(), Some(&0));
        });
    }

    #[test]
    fn a_long_file_name_keeps_its_end() {
        egui::__run_test_ui(|ui| {
            let font = egui::FontId::proportional(14.0);
            let wide = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x;
            let name = |v| format!("rapport-annuel-été-2026-{v}.docx");
            let (a, b) = (middle(ui, &name("v1"), &font, 120.0), middle(ui, &name("v2"), &font, 120.0));
            assert!(a.starts_with("rapp") && a.contains('…') && a.ends_with("v1.docx") && a != b, "{a} {b}");
            assert!(wide(&a) <= 120.0 && wide(&a) > 100.0, "the room is used");
            assert_eq!(middle(ui, "a.txt", &font, 120.0), "a.txt");
            assert_eq!(middle(ui, &name("v1"), &font, 0.0), "…");
        });
    }

    #[test]
    fn plain_drops_emoji_and_em_dashes() {
        assert_eq!(super::plain("\u{2702}\u{fe0f} OFF (Agentic auto)"), "OFF (Agentic auto)");
        assert_eq!(super::plain("pruner loaded — pruning OFF | model: default"), "pruner loaded, pruning OFF | model: default");
        assert_eq!(super::plain("[\u{23f0} —]"), "[ -]");
        assert_eq!(super::plain("\u{1f4b5} $0.0000"), "$0.0000");
        assert_eq!(super::plain("two\nlines"), "two\nlines");
    }
}
