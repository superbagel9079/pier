//! Pier's menus and dropdowns: a card a little under its button and at least as wide, thin rows, the current choice on a
//! grey ground, a filter field when a list is long, and at the foot, once, what the row under the pointer does.

use super::icons::{self, Icon};
use super::style::{self, mix};
use eframe::egui::{self, Color32, Stroke};
use std::sync::Arc;

/// A list with more options than this gets a filter field.
pub const FILTER_OVER: usize = 8;
/// Between the button and its menu.
const GAP: f32 = 4.0;
/// Inside the card, around the rows.
const MARGIN: i8 = 4;
const ROW: f32 = 30.0;
/// The mark's or the icon's column.
const SLOT: f32 = 16.0;
const PAD: f32 = 8.0;

/// A menu's ground: the theme's cards, a touch lighter in a dark one, so it stands off them.
fn ground(ui: &egui::Ui) -> Color32 {
    let t = style::theme(ui);
    if ui.visuals().dark_mode { mix(t.card, t.fg, 0.04) } else { t.card }
}

/// The menu's card: its ground, a neutral edge, a soft shadow.
fn frame(ui: &egui::Ui) -> egui::Frame {
    let t = style::theme(ui);
    let dark = ui.visuals().dark_mode;
    let edge = if dark { mix(t.card, t.fg, 0.10) } else { t.line };
    egui::Frame::new().fill(ground(ui)).stroke(Stroke::new(1.0, edge)).corner_radius(radius(ui)).inner_margin(MARGIN).shadow(egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 34 }),
    })
}

/// A menu's corners: the Corners setting's (square stays square).
fn radius(ui: &egui::Ui) -> u8 {
    style::radius(ui)
}

/// A row's corners, inside the menu's and concentric with them: the menu's less its margin.
fn row_radius(ui: &egui::Ui) -> u8 {
    inner_radius(radius(ui), MARGIN as u8)
}

/// The corners of a box `inset` inside one with corners of `outer`: the same curve's centre, never square unless the
/// outer one is.
pub fn inner_radius(outer: u8, inset: u8) -> u8 {
    if outer == 0 { 0 } else { outer.saturating_sub(inset).max(2) }
}

/// `button`, and its menu under it while open (a click on it opens and closes it). `content` closes the menu with
/// `ui.close()` once something is picked; a click outside closes it too.
pub fn show<R>(ui: &mut egui::Ui, button: egui::Button<'_>, content: impl FnOnce(&mut egui::Ui) -> R) -> (egui::Response, Option<R>) {
    let response = ui.add(button);
    under(ui, response, content)
}

/// The menu under a trigger Pier draws itself (`response` must sense clicks): as `show`.
pub fn under<R>(ui: &egui::Ui, response: egui::Response, content: impl FnOnce(&mut egui::Ui) -> R) -> (egui::Response, Option<R>) {
    let least = response.rect.width() - 2.0 * f32::from(MARGIN);
    // A button at the right of its row, or a menu too wide for the room at its right, opens from the button's right edge:
    // from its left, the menu would run past the window, be pushed back a frame later (a jump), and lose its right
    // border meanwhile. The width is known in time: the first pass is measured, not shown.
    let key = response.id.with("menu width");
    let wide = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
    let past = response.rect.left() + wide + 2.0 * f32::from(MARGIN) > response.ctx.content_rect().right();
    let align = if ui.layout().prefer_right_to_left() || past { egui::RectAlign::BOTTOM_END } else { egui::RectAlign::BOTTOM_START };
    let inner = egui::Popup::menu(&response)
        .align(align)
        .gap(GAP)
        .frame(frame(ui))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            // As wide as its widest row was on the last pass (the first is measured, not shown), never under the
            // button's width: left alone, the rows would take egui's default width for a floating area, 600 points.
            let (opened, width) = begin(ui);
            ui.set_min_width(least);
            ui.set_max_width(width.max(least));
            ui.spacing_mut().item_spacing.y = 1.0;
            let out = content(ui);
            tell(ui);
            // The widest it was since it opened: a search that narrows it does not send it to the other side.
            let before = if width == 0.0 { 0.0 } else { wide };
            let now = ui.data(|d| d.get_temp::<Width>(width_key(ui))).unwrap_or_default().next;
            let widest = before.max(now).max(ui.min_rect().width());
            ui.data_mut(|d| d.insert_temp(key, widest));
            (out, opened)
        });
    let inner = inner.map(|r| {
        let rect = r.response.rect;
        arrive(&response.ctx, &r.response, r.inner.1, egui::pos2(rect.center().x, rect.top()));
        r.inner.0
    });
    (response, inner)
}

/// The menu `ui` is in starts a pass: when it opened, and how wide its rows were on the last one.
fn begin(ui: &egui::Ui) -> (f64, f32) {
    let key = width_key(ui);
    let pass = ui.ctx().cumulative_pass_nr();
    let now = ui.input(|i| i.time);
    ui.data_mut(|d| {
        let w = d.get_temp_mut_or_default::<Width>(key);
        let shown = w.pass + 1 == pass;
        w.used = if shown { w.next } else { 0.0 };
        if !shown {
            w.opened = now;
        }
        w.next = 0.0;
        w.told = std::mem::take(&mut w.tell);
        w.pass = pass;
        (w.opened, w.used)
    })
}

/// A menu opens from where it was asked (`origin`): from a little smaller and 4 px up (egui fades it in meanwhile). Closed,
/// it fades out where it was.
fn arrive(ctx: &egui::Context, menu: &egui::Response, opened: f64, origin: egui::Pos2) {
    let k = super::motion::entrance(ctx, opened, super::motion::SHOW);
    ctx.set_transform_layer(
        menu.layer_id,
        if k < 1.0 { super::motion::grown(origin, k, -4.0) } else { egui::emath::TSTransform::IDENTITY },
    );
    super::motion::leaves(ctx, menu.layer_id);
}

/// A right-click menu on `response`, on Pier's card, `width` wide. `content` closes it with `ui.close()`.
pub fn context<R>(ui: &egui::Ui, response: &egui::Response, width: f32, content: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    egui::Popup::context_menu(response)
        .frame(frame(ui))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let (opened, _) = begin(ui);
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 1.0;
            let out = content(ui);
            tell(ui);
            (out, opened)
        })
        .map(|r| {
            arrive(&response.ctx, &r.response, r.inner.1, r.response.rect.left_top());
            r.inner.0
        })
}

/// The least a menu with a text field is wide: room to type a name in.
const FIELD_WIDTH: f32 = 240.0;

/// A text field as a menu's row: an icon, the text on a lit ground, no box of its own.
pub fn field(ui: &mut egui::Ui, text: &mut String, hint: &str, icon: Icon, limit: usize) -> egui::Response {
    let t = style::theme(ui);
    want_width(ui, FIELD_WIDTH);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW + 2.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, row_radius(ui), mix(ground(ui), t.fg, 0.07));
    let spot = egui::Rect::from_center_size(egui::pos2(rect.left() + PAD + SLOT / 2.0, rect.center().y), egui::vec2(SLOT, SLOT));
    style::paint_icon(ui, icon, spot, 14.0, t.dim);
    let inner = egui::Rect::from_min_max(egui::pos2(spot.right() + 8.0, rect.top()), egui::pos2(rect.right() - PAD, rect.bottom()));
    ui.put(
        inner,
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .char_limit(limit)
            .frame(egui::Frame::NONE)
            .background_color(Color32::TRANSPARENT)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(inner.width()),
    )
}

/// What a menu keeps from one pass to the next: its width (what its rows measured on the last pass, what they measure on
/// this one), when it opened, and what its rows have to say at its foot.
#[derive(Clone, Default)]
struct Width {
    used: f32,
    next: f32,
    pass: u64,
    opened: f64,
    /// On this pass, and on the last one.
    tell: Tell,
    told: Tell,
}

/// What a menu says at its foot, on one line: the explanation of the row under the pointer (or the arrows), else of the
/// current choice; and its height, always kept, so nothing moves from one row to the next.
#[derive(Clone, Default)]
struct Tell {
    lit: Option<Arc<egui::Galley>>,
    chosen: Option<Arc<egui::Galley>>,
    height: f32,
}

/// A menu's explanations end in … past this width: on one line, the room kept is never empty.
const TELL_WIDTH: f32 = 360.0;

/// The menu's foot, when its rows have something to explain.
fn tell(ui: &mut egui::Ui) {
    let key = width_key(ui);
    let now = ui.data(|d| d.get_temp::<Width>(key)).unwrap_or_default().tell;
    if now.height == 0.0 {
        return;
    }
    separator(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), now.height + 6.0), egui::Sense::hover());
    if let Some(g) = now.lit.or(now.chosen) {
        ui.painter().galley(rect.left_top() + egui::vec2(PAD, 1.0), g, style::theme(ui).dim);
    }
}

/// Where the menu `ui` is in keeps its width.
fn width_key(ui: &egui::Ui) -> egui::Id {
    egui::containers::menu::find_menu_root(ui).unique_id.with("pier_menu_width")
}

/// A row says how wide it would like the menu (without the card's margin).
pub fn want_width(ui: &egui::Ui, width: f32) {
    let key = width_key(ui);
    ui.data_mut(|d| {
        let w = d.get_temp_mut_or_default::<Width>(key);
        w.next = w.next.max(width);
    });
}

/// What a row shows of its option at its left (a theme's colours, a gradient), drawn in the room it is given.
pub type Art<'a> = &'a dyn Fn(&egui::Ui, egui::Rect);
/// The same for each option of a list.
pub type ArtOf<'a, T> = &'a dyn Fn(&egui::Ui, egui::Rect, T);
/// Its size.
pub const ART: egui::Vec2 = egui::vec2(44.0, 16.0);

/// A row of a menu: its text, and as asked a project's mark, an icon or a picture of the option, a dim note at the right
/// (a path), keys, and what the menu's foot says while the row is lit.
#[derive(Default)]
pub struct Item<'a> {
    text: &'a str,
    /// `Some`: a choice, on a grey ground when `true`; `None`: an action.
    chosen: Option<bool>,
    mark: Option<&'a std::path::Path>,
    icon: Option<Icon>,
    art: Option<Art<'a>>,
    note: Option<&'a str>,
    keys: &'a [&'a str],
    detail: Option<&'a str>,
    /// In a filtered list, whether it is the lit row: the one the arrows or the pointer reached last.
    lit: Option<bool>,
    /// Where a filter matched, in bytes of `text`: drawn in the accent.
    found: Option<std::ops::Range<usize>>,
    /// What cannot be taken back in the menu (Delete): its text and icon in red, lit in red.
    danger: bool,
}

impl<'a> Item<'a> {
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn new(text: &'a str) -> Self {
        Self { text, ..Self::default() }
    }

    /// A choice, on a grey ground when it is the current one.
    pub fn chosen(mut self, on: bool) -> Self {
        self.chosen = Some(on);
        self
    }

    /// A project's mark before the text, as the user set it.
    pub fn mark(mut self, folder: &'a std::path::Path) -> Self {
        self.mark = Some(folder);
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn art(mut self, art: Option<Art<'a>>) -> Self {
        self.art = art;
        self
    }

    /// A dim note at the right: a folder's path.
    pub fn note(mut self, note: &'a str) -> Self {
        self.note = Some(note);
        self
    }

    /// Keys at the right: `&["Ctrl", "O"]`.
    pub fn keys(mut self, keys: &'a [&'a str]) -> Self {
        self.keys = keys;
        self
    }

    /// What the option does: said at the menu's foot while the row is lit.
    pub fn detail(mut self, detail: &'a str) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = Some(lit);
        self
    }

    /// The part of the text a filter matched.
    pub fn found(mut self, found: Option<std::ops::Range<usize>>) -> Self {
        self.found = found;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let t = style::theme(ui);
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let ink = if self.danger { t.red } else { t.fg };
        let text = ui.painter().layout_job(highlighted(self.text, self.found.clone(), body, ink, t.accent));
        let detail = self.detail.map(|d| {
            let mut job = egui::text::LayoutJob::simple_singleline(d.to_owned(), small.clone(), t.dim);
            job.wrap = egui::text::TextWrapping::truncate_at_width(TELL_WIDTH);
            ui.painter().layout_job(job)
        });
        let keys = (!self.keys.is_empty()).then(|| self.keys.join("+"));
        let note = self.note.map(str::to_owned).or(keys).map(|n| ui.painter().layout_no_wrap(n, small.clone(), t.dim));

        // Left to right: the mark, the icon or the picture, the text; at the right the note or the keys.
        let lead = if self.art.is_some() {
            ART.x + 10.0
        } else if self.mark.is_some() || self.icon.is_some() {
            SLOT + 8.0
        } else {
            0.0
        };
        let right = note.as_ref().map_or(0.0, |n| n.size().x + 24.0);
        let desired = egui::vec2(PAD + lead + text.size().x + right + PAD, ROW);
        want_width(ui, desired.x.max(detail.as_ref().map_or(0.0, |d| d.size().x + 2.0 * PAD)));
        let (rect, response) = ui.allocate_at_least(desired, egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = self.text.to_owned();
        let chosen = self.chosen;
        response.widget_info(|| match chosen {
            Some(on) => egui::WidgetInfo::selected(egui::Role::ListBoxOption, ui.is_enabled(), on, &label),
            None => egui::WidgetInfo::labeled(egui::Role::MenuItem, ui.is_enabled(), &label),
        });
        if self.lit == Some(true) && ui.data(|d| d.get_temp(lit_moved())).unwrap_or(false) {
            ui.scroll_to_rect(rect, None);
        }
        let on = self.lit.unwrap_or(response.hovered()) || response.has_focus();
        if let Some(d) = detail {
            let key = width_key(ui);
            ui.data_mut(|data| {
                let tell = &mut data.get_temp_mut_or_default::<Width>(key).tell;
                tell.height = tell.height.max(d.size().y);
                if on {
                    tell.lit = Some(d);
                } else if chosen == Some(true) {
                    tell.chosen = Some(d);
                }
            });
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let lit = style::hover_fade(ui, &response, on);
        let painter = ui.painter();
        let ground = ground(ui);
        let rest = if chosen == Some(true) { 0.12 } else { 0.0 };
        let fill = if self.danger { mix(ground, t.red, 0.16 * lit) } else { mix(ground, t.fg, rest + (0.07 - rest * 0.3) * lit) };
        if fill != ground {
            painter.rect_filled(rect, row_radius(ui), fill);
        }
        let mut x = rect.left() + PAD;
        let line = rect.center().y;
        let spot = egui::Rect::from_center_size(egui::pos2(x + SLOT / 2.0, line), egui::vec2(SLOT, SLOT));
        if let Some(art) = self.art {
            art(ui, egui::Rect::from_min_size(egui::pos2(x, line - ART.y / 2.0), ART));
        } else if let Some(folder) = self.mark {
            style::paint_folder_mark(painter, spot, folder, style::radius(ui).min(3));
        } else if let Some(icon) = self.icon {
            style::paint_icon(ui, icon, spot, 16.0, if self.danger { t.red } else { t.dim });
        }
        x += lead;
        let text_top = line - text.size().y / 2.0;
        let base = text_top + style::baseline(&text);
        painter.galley(egui::pos2(x, text_top), text, ink);
        if let Some(n) = note {
            painter.galley(egui::pos2(rect.right() - PAD - n.size().x, base - style::baseline(&n)), n, t.dim);
        }
        response
    }
}

/// `text` in `color`, the `found` part in the accent and semibold.
fn highlighted(
    text: &str,
    found: Option<std::ops::Range<usize>>,
    font: egui::FontId,
    color: Color32,
    accent: Color32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let plain = egui::TextFormat::simple(font.clone(), color);
    match found.filter(|r| r.end <= text.len() && text.is_char_boundary(r.start) && text.is_char_boundary(r.end)) {
        Some(r) if !r.is_empty() => {
            job.append(&text[..r.start], 0.0, plain.clone());
            job.append(&text[r.clone()], 0.0, egui::TextFormat::simple(egui::FontId::new(font.size, style::bold()), accent));
            job.append(&text[r.end..], 0.0, plain);
        }
        _ => job.append(text, 0.0, plain),
    }
    job
}

/// A group's title in a menu: small and dim.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.label(egui::RichText::new(text).small().weak());
    });
    ui.add_space(2.0);
}

/// A few short options on one row under their `title` (two rows if they do not fit): the one clicked. The menu stays
/// open, so the new choice is seen.
pub fn choices(ui: &mut egui::Ui, title: &str, options: &[String], current: Option<usize>) -> Option<usize> {
    let t = style::theme(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let galleys: Vec<_> = options.iter().map(|o| ui.painter().layout_no_wrap(o.clone(), small.clone(), t.dim)).collect();
    want_width(ui, galleys.iter().map(|g| g.size().x + 2.0 * PAD).sum());
    heading(ui, title);
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 1.0);
        for (n, g) in galleys.into_iter().enumerate() {
            let on = current == Some(n);
            let (rect, r) = ui.allocate_exact_size(egui::vec2(g.size().x + 2.0 * PAD, 26.0), egui::Sense::click());
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, format!("{title}: {}", options[n])));
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            let lit = style::hover_fade(ui, &r, r.hovered() || r.has_focus());
            let chosen = super::motion::toggle(ui.ctx(), r.id.with("on"), on, super::motion::QUICK);
            ui.painter().rect_filled(rect, row_radius(ui), mix(ground(ui), t.fg, 0.07 * lit * (1.0 - chosen) + 0.13 * chosen));
            style::focus_ring(ui, &r, rect);
            ui.painter().galley_with_override_text_color(rect.center() - g.size() / 2.0, g, mix(t.dim, t.fg, lit.max(chosen)));
            if r.clicked() {
                pick = Some(n);
            }
        }
    });
    ui.add_space(2.0);
    pick
}

/// A hairline between groups.
pub fn separator(ui: &mut egui::Ui) {
    let t = style::theme(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 7.0), egui::Sense::hover());
    let y = rect.center().y.round() - 0.5;
    ui.painter().hline(rect.left() + 6.0..=rect.right() - 6.0, y, Stroke::new(1.0, mix(ground(ui), t.fg, 0.10)));
}

/// A dim line of help in a menu, wrapped at a menu's width: a label would take all the screen's while the menu is
/// measured.
pub fn note(ui: &mut egui::Ui, text: &str) {
    let dim = style::theme(ui).dim;
    note_in(ui, text, dim);
}

/// A note in the error colour: what went wrong.
pub fn error(ui: &mut egui::Ui, text: &str) {
    let red = ui.visuals().error_fg_color;
    note_in(ui, text, red);
}

fn note_in(ui: &mut egui::Ui, text: &str, color: Color32) {
    let small = egui::TextStyle::Small.resolve(ui.style());
    let wrap = (ui.available_width() - 2.0 * PAD).max(NOTE_WIDTH);
    let galley = ui.painter().layout(text.to_owned(), small, color, wrap);
    want_width(ui, PAD + galley.size().x + PAD);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(PAD + galley.size().x + PAD, galley.size().y + 6.0), egui::Sense::hover());
    ui.painter().galley(rect.left_top() + egui::vec2(PAD, 3.0), galley, color);
}

/// A menu's help line wraps at the menu's width, or this if the menu is narrower.
const NOTE_WIDTH: f32 = 260.0;

/// Whether the lit row moved at this frame other than under the pointer: it is brought into sight.
fn lit_moved() -> egui::Id {
    egui::Id::NULL.with("menu lit moved")
}

/// A long list's filter: a search field at the top of the menu, focused as it opens. The lit row is the current choice at
/// first, then where the arrows or the pointer take it; Enter picks it.
pub struct Filter {
    id: egui::Id,
    pub text: String,
    lit: usize,
    step: isize,
    enter: bool,
    /// The menu opened at this pass.
    fresh: bool,
}

#[derive(Clone, Default)]
struct FilterState {
    text: String,
    lit: usize,
    /// The pass it was last shown in: a menu opened again starts empty.
    pass: u64,
}

impl Filter {
    /// Draws the field; call it first in the menu, then `rows` with the number of matches.
    pub fn show(ui: &mut egui::Ui, id: egui::Id, hint: &str) -> Self {
        let pass = ui.ctx().cumulative_pass_nr();
        let mut state: FilterState = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let fresh = state.pass + 1 < pass;
        if fresh {
            state = FilterState::default();
        }
        // Taken before the field sees them: a single-line field would move its cursor with them. Once Tab has gone on to a
        // row, they are the row's.
        let field_id = id.with("field");
        let typing = ui.memory(|m| m.focused().is_none_or(|f| f == field_id));
        let (up, down, enter) = if !typing {
            Default::default()
        } else {
            ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                )
            })
        };
        ui.data_mut(|d| d.insert_temp(lit_moved(), up || down || fresh));
        let t = style::theme(ui);
        let field = ui
            .horizontal(|ui| {
                ui.add_space(PAD - 2.0);
                let (spot, _) = ui.allocate_exact_size(egui::vec2(SLOT, ROW), egui::Sense::hover());
                style::paint_icon(ui, icons::SEARCH, spot, 14.0, t.dim);
                ui.add(
                    egui::TextEdit::singleline(&mut state.text)
                        .id(field_id)
                        .hint_text(hint)
                        .frame(egui::Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(f32::INFINITY),
                )
            })
            .inner;
        if fresh || ui.memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        if field.changed() {
            state.lit = 0;
        }
        separator(ui);
        state.pass = pass;
        let filter = Filter { id, text: state.text.clone(), lit: state.lit, step: isize::from(down) - isize::from(up), enter, fresh };
        ui.data_mut(|d| d.insert_temp(id, state));
        filter
    }

    /// Where `text` matches the filter (case ignored), or `None` for no match; the whole filter empty matches all.
    pub fn find(&self, text: &str) -> Option<Option<std::ops::Range<usize>>> {
        found_in(text, &self.text)
    }

    /// With `count` rows matching, `current` the one chosen now: the lit one and, if Enter was pressed, the one it picked.
    pub fn rows(&mut self, ui: &egui::Ui, count: usize, current: Option<usize>) -> (usize, Option<usize>) {
        if count == 0 {
            return (0, None);
        }
        if self.fresh {
            self.lit = current.unwrap_or(0);
        }
        self.lit = self.lit.saturating_add_signed(self.step).min(count - 1);
        let picked = self.enter.then_some(self.lit);
        let lit = self.lit;
        ui.data_mut(|d| d.get_temp_mut_or_default::<FilterState>(self.id).lit = lit);
        (lit, picked)
    }

    /// The pointer moved onto row `n` (`row`): it is the lit one from now on. At rest there, it leaves it to the arrows.
    pub fn follow(&self, ui: &egui::Ui, n: usize, row: &egui::Response) {
        if row.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            ui.data_mut(|d| d.get_temp_mut_or_default::<FilterState>(self.id).lit = n);
        }
    }
}

/// Where `needle` is in `text`, case ignored: `Some(None)` for an empty needle (everything matches), `None` for no match.
fn found_in(text: &str, needle: &str) -> Option<Option<std::ops::Range<usize>>> {
    let needle = needle.trim();
    if needle.is_empty() {
        return Some(None);
    }
    // ASCII-lowered both sides keep byte offsets; other letters are compared as they are.
    let (hay, pin) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    hay.find(&pin).map(|at| Some(at..at + pin.len()))
}

/// Picks one of `options` from a menu under `button`: the current one on a grey ground, a filter past `FILTER_OVER`, a
/// picture before each when `art` draws one, and at the foot the lit one's detail when `details` has them (same order;
/// empty for none). Returns the lit option while the menu is open: a setting that can be tried
/// before it is chosen shows it.
pub fn choose<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    button: egui::Response,
    value: &mut T,
    options: &[(T, &str)],
    details: &[&str],
    art: Option<ArtOf<T>>,
) -> Option<T> {
    let filter_id = button.id.with("menu_filter");
    let (_, picked) = under(ui, button, |ui| {
        let mut filter = (options.len() > FILTER_OVER).then(|| Filter::show(ui, filter_id, "Filter"));
        let matches: Vec<(usize, Option<std::ops::Range<usize>>)> = options
            .iter()
            .enumerate()
            .filter_map(|(i, (_, label))| match &filter {
                Some(f) => f.find(label).map(|found| (i, found)),
                None => Some((i, None)),
            })
            .collect();
        let current = matches.iter().position(|(i, _)| options[*i].0 == *value);
        let (lit, entered) = filter.as_mut().map_or((usize::MAX, None), |f| f.rows(ui, matches.len(), current));
        let mut pick = entered.map(|n| matches[n].0);
        let mut tried = filter.as_ref().and(matches.get(lit)).map(|m| m.0);
        super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(360.0), [false, true], |ui| {
            if matches.is_empty() {
                note(ui, "Nothing matches.");
            }
            for (n, (i, found)) in matches.iter().enumerate() {
                let (v, label) = options[*i];
                let draw = art.map(|art| move |ui: &egui::Ui, rect| art(ui, rect, v));
                let mut item = Item::new(label).chosen(v == *value).found(found.clone()).art(draw.as_ref().map(|d| d as Art<'_>));
                if let Some(d) = details.get(*i) {
                    item = item.detail(d);
                }
                if filter.is_some() {
                    item = item.lit(n == lit);
                }
                let r = item.show(ui);
                match &filter {
                    Some(f) => f.follow(ui, n, &r),
                    None if r.hovered() || r.has_focus() => tried = Some(*i),
                    None => {}
                }
                if r.clicked() {
                    pick = Some(*i);
                }
            }
        });
        if pick.is_some() {
            ui.close();
        }
        (pick, tried)
    });
    let (pick, tried) = picked?;
    if let Some(i) = pick {
        *value = options[i].0;
        return None;
    }
    tried.map(|i| options[i].0)
}

#[cfg(test)]
mod tests {
    use super::{egui, found_in};
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_filter_finds_its_text_whatever_the_case() {
        assert_eq!(found_in("Cascadia Mono", ""), Some(None));
        assert_eq!(found_in("Cascadia Mono", "  "), Some(None));
        assert_eq!(found_in("Cascadia Mono", "mono"), Some(Some(9..13)));
        assert_eq!(found_in("Cascadia Mono", "CAS"), Some(Some(0..3)));
        assert_eq!(found_in("Cascadia Mono", "arial"), None);
        // Accented letters keep their byte offsets.
        assert_eq!(found_in("Rosé Pine", "pine"), Some(Some(6..10)));
    }

    /// Where a menu 240 points wide stands, on each picture that shows it, under a button at `x` in a window 1000 wide.
    fn lefts(x: f32) -> Vec<f32> {
        let mut h = egui_kittest::Harness::builder().with_size([1000.0, 400.0]).build_ui(move |ui| {
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.add_space(x - ui.cursor().left());
                super::show(ui, egui::Button::new("open"), |ui| {
                    let r = ui.allocate_response(egui::vec2(super::FIELD_WIDTH, 30.0), egui::Sense::hover());
                    if !ui.is_sizing_pass() {
                        ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<f32>>(egui::Id::NULL.with("lefts")).push(r.rect.left()));
                    }
                });
            });
        });
        h.get_by_label("open").click();
        h.run_steps(6);
        h.ctx.data(|d| d.get_temp(egui::Id::NULL.with("lefts"))).unwrap_or_default()
    }

    #[test]
    fn a_menu_opens_under_its_buttons_left_edge_while_there_is_room() {
        let margin = f32::from(super::MARGIN);
        let roomy = lefts(700.0);
        assert!(!roomy.is_empty() && roomy.iter().all(|l| (l - 700.0 - margin).abs() < 2.0), "{roomy:?}");
        let near_the_edge = lefts(900.0);
        assert!(!near_the_edge.is_empty() && near_the_edge.iter().all(|l| *l + super::FIELD_WIDTH < 1000.0), "{near_the_edge:?}");
        assert!(near_the_edge.windows(2).all(|w| w[0] == w[1]), "it does not jump: {near_the_edge:?}");
    }
}
