//! Hover help, and the box over the page that looks like it.

use super::{Theme, mix};
use crate::app::motion;
use eframe::egui::{self, Color32, RichText, Shadow, Stroke, TextStyle};
use std::sync::atomic::{AtomicBool, Ordering};

/// Hover help as Pier draws it, in place of egui's tooltip: beside the widget (right of the rail's icons, under or over
/// the rest, at the pointer along a wide row): a small label on a ground of its own; a shortcut at the end of the text, as
/// in "New conversation (Ctrl+T)", drawn dimmer after it; a text on two lines as a first line and a dimmer detail.
pub trait Tip {
    fn tip(self, text: impl AsRef<str>) -> Self;
}

impl Tip for egui::Response {
    fn tip(self, text: impl AsRef<str>) -> Self {
        show_tip(&self, text.as_ref());
        self
    }
}

/// The setting's "Translucent" hover help.
pub(super) static TRANSLUCENT_TIPS: AtomicBool = AtomicBool::new(false);
/// How far the help is from its widget.
const TIP_GAP: f32 = 6.0;
const TIP_WIDTH: f32 = 280.0;

/// The help's parts: its text, an optional detail (after the first line), the keys of a shortcut it ends with.
fn tip_parts(text: &str) -> (String, Option<String>, Vec<String>) {
    let (first, rest) = match text.split_once('\n') {
        Some((a, b)) => (a, Some(b.trim().to_owned()).filter(|b| !b.is_empty())),
        None => (text, None),
    };
    let first = first.trim();
    let named = ["Enter", "Escape", "Esc", "Tab", "Space", "Backspace", "Delete", "Up", "Down", "Left", "Right", "Home", "End"];
    let keys_of = |s: &str| -> Option<Vec<String>> {
        let parts: Vec<&str> = if s.ends_with("++") { vec![s.trim_end_matches("++"), "+"] } else { s.split('+').collect() };
        let modifier = |k: &str| matches!(k, "Ctrl" | "Alt" | "Shift");
        let key = |k: &str| named.contains(&k) || k.chars().count() == 1 || (k.starts_with('F') && k[1..].parse::<u8>().is_ok());
        let ok = match parts.as_slice() {
            [one] => named.contains(one),
            [mods @ .., last] => mods.iter().all(|m| modifier(m)) && key(last),
            [] => false,
        };
        ok.then(|| parts.iter().map(|k| (*k).to_owned()).collect())
    };
    // The whole text a shortcut ("Escape"), or one in brackets at the end, before an optional full stop.
    if let Some(keys) = keys_of(first) {
        return (String::new(), rest, keys);
    }
    let trimmed = first.strip_suffix('.').unwrap_or(first);
    if let Some(open) = trimmed.rfind(" (")
        && let Some(inner) = trimmed[open + 2..].strip_suffix(')')
        && let Some(keys) = keys_of(inner)
    {
        let stop = if trimmed.len() < first.len() { "." } else { "" };
        return (format!("{}{stop}", &trimmed[..open]), rest, keys);
    }
    (first.to_owned(), rest, vec![])
}

/// The help last shown: for which widget, on which pass, since when, when last, and whether it slid in.
#[derive(Clone, Copy)]
struct TipSeen {
    id: egui::Id,
    pass: u64,
    since: f64,
    at: f64,
    slides: bool,
    /// Along a wide row: where the pointer was when the help came, which it stays under.
    x: Option<f32>,
}

fn tip_key() -> egui::Id {
    egui::Id::NULL.with("pier_tip_seen")
}

/// A box over the page (a project's conversations): a card of the theme's, as the menus are, with a fine edge, solid or
/// translucent as the hover help's setting says.
pub fn floating(ctx: &egui::Context) -> egui::Frame {
    let dark = ctx.global_style().visuals.dark_mode;
    let t = Theme::of(dark);
    let translucent = TRANSLUCENT_TIPS.load(Ordering::Relaxed);
    let shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if dark { 90 } else { 30 }) };
    egui::Frame::new()
        .fill(if translucent { t.card.gamma_multiply(0.88) } else { t.card })
        .stroke(Stroke::new(1.0, if dark { mix(t.card, t.fg, 0.16) } else { t.line }))
        // The Corners setting's radius, as every box.
        .corner_radius(ctx.global_style().visuals.widgets.noninteractive.corner_radius)
        // Seen through the box, its shadow would only darken it.
        .shadow(if translucent { Shadow::NONE } else { shadow })
}

fn show_tip(response: &egui::Response, text: &str) {
    let ctx = &response.ctx;
    // What egui's own on_hover_text does for screen readers: the help names an icon-only button.
    if ctx.has_accesskit_node(response.id) {
        ctx.accesskit_node_builder(response.id, |node| {
            if node.description().is_none() {
                node.set_description(text);
            }
            if node.role() != egui::accesskit::Role::Label && node.labelled_by().is_empty() && node.label().is_none_or(str::is_empty) {
                node.set_label(text);
            }
        });
    }
    // Asked by every widget with help at every frame: only one under the pointer (or whose tip is open) can show it,
    // as egui's own Tooltip decides; the rest stop here, before the theme, the frame and the text are worked out.
    if !(response.contains_pointer() || response.is_tooltip_open() || ctx.memory(|m| m.everything_is_visible())) {
        return;
    }
    // It comes in from 4 px further out (with egui's fade); from one icon to the next it is simply there.
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let seen = ctx.data(|d| d.get_temp::<TipSeen>(tip_key()));
    let same = seen.filter(|s| s.id == response.id && s.pass + 1 >= pass);
    let (since, slides) = match seen {
        Some(s) if same.is_some() => (s.since, s.slides),
        Some(s) if now - s.at < 0.5 => (now, false),
        _ => (now, true),
    };
    // Every widget with help asks on every frame: only a help that shows asks for the next frame.
    let length = motion::length(motion::QUICK);
    let arrived = if slides && length > 0.0 { motion::eased((now - since) as f32 / length) } else { 1.0 };
    // A disabled widget says why too (Allow while it arms, Queue for after).
    let tip = if response.enabled() {
        egui::containers::Tooltip::for_enabled(response)
    } else {
        egui::containers::Tooltip::for_disabled(response)
    };
    let mut tip = tip.gap(TIP_GAP + 4.0 * (1.0 - arrived)).width(TIP_WIDTH);
    let rect = response.rect;
    // In the rail, to the right; along a row wider than 400 points, where the pointer was when it came (it stays there
    // while the pointer moves on the row); elsewhere centred under (or over) it.
    let x = match same.and_then(|s| s.x) {
        Some(x) => Some(x),
        // Wider than a button can be: a settings row, a card across the page.
        None => ctx.input(|i| i.pointer.hover_pos()).map(|p| p.x).filter(|_| rect.width() > 400.0),
    };
    let anchor = match x {
        Some(x) => egui::Rect::from_x_y_ranges(x..=x, rect.y_range()),
        None => rect,
    };
    const BESIDE: [egui::RectAlign; 3] = [egui::RectAlign::RIGHT, egui::RectAlign::BOTTOM, egui::RectAlign::TOP];
    const UNDER: [egui::RectAlign; 4] = [egui::RectAlign::BOTTOM, egui::RectAlign::TOP, egui::RectAlign::RIGHT, egui::RectAlign::LEFT];
    const OVER: [egui::RectAlign; 4] = [egui::RectAlign::TOP, egui::RectAlign::BOTTOM, egui::RectAlign::RIGHT, egui::RectAlign::LEFT];
    // Near the window's foot (the composer, the column's last line) the help opens upwards: under, it had no room and
    // was pushed back over its own widget.
    let low = rect.bottom() > ctx.content_rect().bottom() - 120.0;
    let aligns: &'static [egui::RectAlign] = if rect.right() <= 56.0 {
        &BESIDE
    } else if low {
        &OVER
    } else {
        &UNDER
    };
    let dark = ctx.global_style().visuals.dark_mode;
    let t = Theme::of(dark);
    // Lighter than the menus (darker on a light theme), so it needs neither edge nor shadow.
    let fill = mix(t.card, t.fg, if dark { 0.16 } else { 0.12 });
    let quiet = mix(fill, t.fg, 0.72);
    let corner = ctx.global_style().visuals.widgets.noninteractive.corner_radius.nw.min(6);
    let frame = egui::Frame::new()
        .fill(if TRANSLUCENT_TIPS.load(Ordering::Relaxed) { fill.gamma_multiply(0.85) } else { fill })
        .corner_radius(corner)
        .inner_margin(egui::Margin::symmetric(8, 4));
    tip.popup = tip.popup.anchor(anchor).align(aligns[0]).align_alternatives(aligns).frame(frame);
    let (main, detail, keys) = tip_parts(text);
    let shown = tip.show(|ui| {
        ui.set_max_width(TIP_WIDTH);
        ui.spacing_mut().item_spacing = egui::vec2(9.0, 1.0);
        let small = TextStyle::Small.resolve(ui.style());
        let label = |text: &str, color| egui::Label::new(RichText::new(text).font(small.clone()).color(color)).wrap();
        ui.horizontal(|ui| {
            if !main.is_empty() {
                ui.add(label(&main, t.fg));
            }
            if !keys.is_empty() {
                ui.add(label(&keys.join("+"), if main.is_empty() { t.fg } else { quiet }));
            }
        });
        if let Some(detail) = &detail {
            ui.add(label(detail, quiet));
        }
        // How the box shows: its first pass is only measured (invisible), then egui fades it in.
        if ui.is_visible() { ui.opacity() } else { 0.0 }
    });
    if let Some(shown) = shown {
        motion::leaves(ctx, shown.response.layer_id);
        ctx.data_mut(|d| d.insert_temp(tip_key(), TipSeen { id: response.id, pass, since, at: now, slides, x }));
        if arrived < 1.0 {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hint_splits_into_text_detail_and_keys() {
        let keys = |k: &[&str]| k.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(tip_parts("New conversation (Ctrl+T)"), ("New conversation".into(), None, keys(&["Ctrl", "T"])));
        assert_eq!(tip_parts("Settings (Ctrl+,)"), ("Settings".into(), None, keys(&["Ctrl", ","])));
        assert_eq!(tip_parts("Escape"), (String::new(), None, keys(&["Escape"])));
        assert_eq!(tip_parts("Stops Pi's run (Escape)"), ("Stops Pi's run".into(), None, keys(&["Escape"])));
        // A full stop after the keys stays with the text; the second line is the detail.
        let detail = Some("Edit the list from the mode menu.".to_owned());
        assert_eq!(
            tip_parts("Adds it to the list (Alt+A).\nEdit the list from the mode menu."),
            ("Adds it to the list.".into(), detail, keys(&["Alt", "A"]))
        );
        // Brackets that are not keys stay as they are.
        assert_eq!(tip_parts("Close (stops its Pi)"), ("Close (stops its Pi)".into(), None, vec![]));
        assert_eq!(tip_parts("Model (a)"), ("Model (a)".into(), None, vec![]));
    }
}
