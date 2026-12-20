//! Pier's menus and dropdowns: a card a little under its button and at least as wide, rows that light up in the
//! accent, a check on the current choice, a filter field when a list is long, and under an option that needs it, a
//! line saying what it does.

use super::icons::{self, Icon};
use super::style::{self, mix};
use eframe::egui::{self, Color32, Stroke};

/// A list with more options than this gets a filter field.
pub const FILTER_OVER: usize = 8;
/// Between the button and its menu.
const GAP: f32 = 4.0;
/// Inside the card, around the rows.
const MARGIN: i8 = 4;
const ROW: f32 = 30.0;
/// The check's column, then the mark's or the icon's.
const SLOT: f32 = 16.0;
const PAD: f32 = 8.0;

/// The menu's card, from the theme: its card colour, a neutral edge, a soft shadow.
fn frame(ui: &egui::Ui) -> egui::Frame {
    let t = style::theme(ui);
    let dark = ui.visuals().dark_mode;
    let edge = if dark { mix(t.card, t.fg, 0.08) } else { t.line };
    egui::Frame::new().fill(t.card).stroke(Stroke::new(1.0, edge)).corner_radius(radius(ui)).inner_margin(MARGIN).shadow(egui::Shadow {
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
    let mut opened = 0.0;
    // A button in the right half opens its menu from its right edge: from its left, the menu would run past the
    // window, be pushed back a frame later (a jump), and lose its right border meanwhile.
    let screen = response.ctx.content_rect();
    let align = if response.rect.center().x > screen.center().x { egui::RectAlign::BOTTOM_END } else { egui::RectAlign::BOTTOM_START };
    let inner = egui::Popup::menu(&response)
        .align(align)
        .gap(GAP)
        .frame(frame(ui))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            // As wide as its widest row was on the last pass (the first is measured, not shown), never under the
            // button's width: left alone, the rows would take egui's default width for a floating area, 600 points.
            let key = width_key(ui);
            let pass = ui.ctx().cumulative_pass_nr();
            let now = ui.input(|i| i.time);
            let width = ui.data_mut(|d| {
                let w = d.get_temp_mut_or_default::<Width>(key);
                let shown = w.pass + 1 == pass;
                w.used = if shown { w.next } else { 0.0 };
                if !shown {
                    w.opened = now;
                }
                opened = w.opened;
                w.next = 0.0;
                w.rows = 0;
                w.pass = pass;
                w.used
            });
            ui.set_min_width(least);
            ui.set_max_width(width.max(least));
            ui.spacing_mut().item_spacing.y = 1.0;
            content(ui)
        });
    // It opens from its button: from a little smaller and 4 px up, over 140 ms (egui fades it in meanwhile).
    if let Some(inner) = &inner {
        let ctx = &response.ctx;
        let k = super::motion::entrance(ctx, opened, 0.0, 0.14);
        let rect = inner.response.rect;
        let origin = egui::pos2(rect.center().x, rect.top()).to_vec2();
        let s = 0.96 + 0.04 * k;
        let transform = egui::emath::TSTransform::from_translation(origin + egui::vec2(0.0, -4.0 * (1.0 - k)))
            * egui::emath::TSTransform::from_scaling(s)
            * egui::emath::TSTransform::from_translation(-origin);
        ctx.set_transform_layer(inner.response.layer_id, if k < 1.0 { transform } else { egui::emath::TSTransform::IDENTITY });
    }
    (response, inner.map(|r| r.inner))
}

/// A right-click menu on `response`, on Pier's card, `width` wide. `content` closes it with `ui.close()`.
pub fn context<R>(ui: &egui::Ui, response: &egui::Response, width: f32, content: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    egui::Popup::context_menu(response)
        .frame(frame(ui))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 1.0;
            content(ui)
        })
        .map(|r| r.inner)
}

/// A text field as a menu's row: an icon, the text on a lit ground, no box of its own.
pub fn field(ui: &mut egui::Ui, text: &mut String, hint: &str, icon: Icon, limit: usize) -> egui::Response {
    let t = style::theme(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW + 2.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, row_radius(ui), mix(t.card, t.fg, 0.07));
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

/// A menu's width: what its rows measured on the last pass, what they measure on this one; and when it opened, and
/// how many rows came in so far this pass (each comes 15 ms after the one above).
#[derive(Clone, Copy, Default)]
struct Width {
    used: f32,
    next: f32,
    pass: u64,
    opened: f64,
    rows: u32,
}

/// How far the next row of the menu `ui` is in has come in: 0 to 1.
fn row_entrance(ui: &egui::Ui) -> f32 {
    let key = width_key(ui);
    let (opened, row) = ui.data_mut(|d| {
        let w = d.get_temp_mut_or_default::<Width>(key);
        w.rows += 1;
        (w.opened, w.rows - 1)
    });
    super::motion::entrance(ui.ctx(), opened, 0.03 + 0.015 * row.min(8) as f32, 0.12)
}

/// Where the menu `ui` is in keeps its width.
fn width_key(ui: &egui::Ui) -> egui::Id {
    egui::containers::menu::find_menu_root(ui).unique_id.with("pier_menu_width")
}

/// A row says how wide it would like the menu (without the card's margin).
fn want_width(ui: &egui::Ui, width: f32) {
    let key = width_key(ui);
    ui.data_mut(|d| {
        let w = d.get_temp_mut_or_default::<Width>(key);
        w.next = w.next.max(width);
    });
}

/// A row of a menu: its text, and as asked a check, a project's mark or an icon, a dim note at the right (a path),
/// keys, a line under it saying what it does.
#[derive(Default)]
pub struct Item<'a> {
    text: &'a str,
    /// `Some`: a choice, checked when `true`; `None`: an action, with no check column.
    chosen: Option<bool>,
    mark: Option<&'a std::path::Path>,
    icon: Option<Icon>,
    note: Option<&'a str>,
    keys: &'a [&'a str],
    detail: Option<&'a str>,
    /// Lit as under the pointer: the row the arrows reached in a filtered list.
    lit: bool,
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

    /// A choice, checked when it is the current one.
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

    /// A dim note at the right: a folder's path.
    pub fn note(mut self, note: &'a str) -> Self {
        self.note = Some(note);
        self
    }

    /// Keys at the right, each in its cap: `&["Ctrl", "O"]`.
    pub fn keys(mut self, keys: &'a [&'a str]) -> Self {
        self.keys = keys;
        self
    }

    /// A line under the text saying what the option does.
    pub fn detail(mut self, detail: &'a str) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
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
        let detail = self.detail.map(|d| ui.painter().layout(d.to_owned(), small.clone(), t.dim, 280.0));
        let note = self.note.map(|n| ui.painter().layout_no_wrap(n.to_owned(), small.clone(), t.dim));
        let caps: Vec<_> = self
            .keys
            .iter()
            .map(|k| ui.painter().layout_no_wrap((*k).to_owned(), egui::FontId::proportional(style::text::MICRO), t.dim))
            .collect();
        let caps_width: f32 = caps.iter().map(|g| cap_width(g) + 3.0).sum();

        // Left to right: the check's column, the mark or icon, the text; at the right the note or the keys.
        let check = if self.chosen.is_some() { SLOT + 6.0 } else { 0.0 };
        let lead = if self.mark.is_some() || self.icon.is_some() { SLOT + 8.0 } else { 0.0 };
        let text_width = text.size().x.max(detail.as_ref().map_or(0.0, |d| d.size().x));
        let right = note.as_ref().map_or(0.0, |n| n.size().x + 24.0) + if caps.is_empty() { 0.0 } else { caps_width + 21.0 };
        let height = detail.as_ref().map_or(ROW, |d| ROW + d.size().y + 1.0);
        let desired = egui::vec2(PAD + check + lead + text_width + right + PAD, height);
        want_width(ui, desired.x);
        let (rect, response) = ui.allocate_at_least(desired, egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = self.text.to_owned();
        let chosen = self.chosen;
        response.widget_info(|| match chosen {
            Some(on) => egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, on, &label),
            None => egui::WidgetInfo::labeled(egui::Role::MenuItem, true, &label),
        });
        let arrived = row_entrance(ui);
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let lit = style::hover_fade(ui, &response, response.hovered() || self.lit || response.has_focus());
        // The rows come in one after the other as the menu opens.
        let before = ui.opacity();
        ui.multiply_opacity(arrived);
        let painter = ui.painter();
        if lit > 0.0 {
            let tint = if self.danger { t.red } else { t.accent };
            painter.rect_filled(rect, row_radius(ui), mix(t.card, tint, 0.18).gamma_multiply(lit));
        }
        let mut x = rect.left() + PAD;
        // The first line's middle: the text, the check, the mark sit on it; the detail goes under.
        let line = rect.top() + ROW / 2.0;
        if self.chosen == Some(true) {
            let spot = egui::Rect::from_center_size(egui::pos2(x + SLOT / 2.0, line), egui::vec2(SLOT, SLOT));
            style::paint_icon(ui, icons::CHECK, spot, 14.0, t.accent);
        }
        x += check;
        let spot = egui::Rect::from_center_size(egui::pos2(x + SLOT / 2.0, line), egui::vec2(SLOT, SLOT));
        if let Some(folder) = self.mark {
            style::paint_folder_mark(painter, spot, folder, style::radius(ui).min(3));
        } else if let Some(icon) = self.icon {
            style::paint_icon(ui, icon, spot, 16.0, if self.danger { t.red } else { t.dim });
        }
        x += lead;
        let text_top = line - text.size().y / 2.0;
        painter.galley(egui::pos2(x, text_top), text, ink);
        if let Some(d) = detail {
            painter.galley(egui::pos2(x, text_top + ROW / 2.0 + 3.0), d, t.dim);
        }
        let mut end = rect.right() - PAD;
        for g in caps.into_iter().rev() {
            let cap = egui::Rect::from_min_max(egui::pos2(end - cap_width(&g), line - 9.0), egui::pos2(end, line + 9.0));
            painter.rect_filled(cap, style::radius(ui).min(4), mix(t.card, t.accent, 0.22));
            painter.galley(cap.center() - g.size() / 2.0, g, t.dim);
            end = cap.left() - 3.0;
        }
        if let Some(n) = note {
            painter.galley(egui::pos2(end - n.size().x, line - n.size().y / 2.0), n, t.dim);
        }
        ui.set_opacity(before);
        response
    }
}

fn cap_width(galley: &egui::Galley) -> f32 {
    (galley.size().x + 10.0).max(18.0)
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

/// A hairline between groups.
pub fn separator(ui: &mut egui::Ui) {
    let t = style::theme(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 7.0), egui::Sense::hover());
    let y = rect.center().y.round() - 0.5;
    ui.painter().hline(rect.left() + 6.0..=rect.right() - 6.0, y, Stroke::new(1.0, mix(t.card, t.fg, 0.10)));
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

/// A long list's filter: a search field at the top of the menu, focused as it opens. The arrows move the lit row,
/// Enter picks it.
pub struct Filter {
    id: egui::Id,
    pub text: String,
    lit: usize,
    step: isize,
    enter: bool,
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
        // Taken before the field sees them: a single-line field would move its cursor with them.
        let (up, down, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        let t = style::theme(ui);
        let field = ui
            .horizontal(|ui| {
                ui.add_space(PAD - 2.0);
                let (spot, _) = ui.allocate_exact_size(egui::vec2(SLOT, ROW), egui::Sense::hover());
                style::paint_icon(ui, icons::SEARCH, spot, 14.0, t.dim);
                ui.add(
                    egui::TextEdit::singleline(&mut state.text)
                        .hint_text(hint)
                        .frame(egui::Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .desired_width(f32::INFINITY),
                )
            })
            .inner;
        if fresh || (!field.has_focus() && state.text.is_empty()) {
            field.request_focus();
        }
        if field.changed() {
            state.lit = 0;
        }
        separator(ui);
        state.pass = pass;
        let filter = Filter { id, text: state.text.clone(), lit: state.lit, step: isize::from(down) - isize::from(up), enter };
        ui.data_mut(|d| d.insert_temp(id, state));
        filter
    }

    /// Where `text` matches the filter (case ignored), or `None` for no match; the whole filter empty matches all.
    pub fn find(&self, text: &str) -> Option<Option<std::ops::Range<usize>>> {
        found_in(text, &self.text)
    }

    /// With `count` rows matching: the lit one (the arrows moved it) and, if Enter was pressed, the one it picked.
    pub fn rows(&mut self, ui: &egui::Ui, count: usize) -> (usize, Option<usize>) {
        if count == 0 {
            return (0, None);
        }
        self.lit = self.lit.saturating_add_signed(self.step).min(count - 1);
        let picked = self.enter.then_some(self.lit);
        let lit = self.lit;
        ui.data_mut(|d| d.get_temp_mut_or_default::<FilterState>(self.id).lit = lit);
        (lit, picked)
    }

    /// The help line at the bottom.
    pub fn footer(ui: &mut egui::Ui) {
        separator(ui);
        note(ui, "Arrows to move, Enter to pick");
        ui.add_space(2.0);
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

/// Picks one of `options` from a menu under `button`: a check on the current one, a filter past `FILTER_OVER`, and
/// under each option its detail when `details` has one (same order; empty for none).
pub fn choose<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    button: egui::Button<'_>,
    value: &mut T,
    options: &[(T, &str)],
    details: &[&str],
) -> egui::Response {
    let filter_id = ui.next_auto_id().with("menu_filter");
    let (response, picked) = show(ui, button, |ui| {
        let mut filter = (options.len() > FILTER_OVER).then(|| Filter::show(ui, filter_id, "Filter"));
        let matches: Vec<(usize, Option<std::ops::Range<usize>>)> = options
            .iter()
            .enumerate()
            .filter_map(|(i, (_, label))| match &filter {
                Some(f) => f.find(label).map(|found| (i, found)),
                None => Some((i, None)),
            })
            .collect();
        let (lit, entered) = filter.as_mut().map_or((usize::MAX, None), |f| f.rows(ui, matches.len()));
        let mut pick = entered.map(|n| matches[n].0);
        super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(360.0), [false, true], |ui| {
            if matches.is_empty() {
                note(ui, "Nothing matches.");
            }
            for (n, (i, found)) in matches.iter().enumerate() {
                let (v, label) = options[*i];
                let mut item = Item::new(label).chosen(v == *value).lit(n == lit).found(found.clone());
                if let Some(d) = details.get(*i).filter(|d| !d.is_empty()) {
                    item = item.detail(d);
                }
                if item.show(ui).clicked() {
                    pick = Some(*i);
                }
            }
        });
        if filter.is_some() {
            Filter::footer(ui);
        }
        if pick.is_some() {
            ui.close();
        }
        pick
    });
    if let Some(Some(i)) = picked {
        *value = options[i].0;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::found_in;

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
}
