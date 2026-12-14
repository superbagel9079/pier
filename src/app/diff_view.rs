//! A unified diff drawn line by line: added in green, removed in red, hunk headers in the link color.

use eframe::egui::{self, RichText};
use pier::session::diff::{LineKind, classify};

/// Scrolls past `max_height`; only the visible lines are laid out, so a long diff costs little per frame.
/// `id`: distinct per diff on screen, so each keeps its own scroll position.
pub fn show(ui: &mut egui::Ui, id: impl egui::AsIdSalt, diff: &str, max_height: f32) {
    let lines = classify(diff);
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    let mark = super::style::paint_mark(ui);
    let out = egui::ScrollArea::both().id_salt(id).max_height(max_height).auto_shrink([false, true]).show_rows(
        ui,
        row_height,
        lines.len(),
        |ui, range| {
            let v = ui.visuals().clone();
            for (kind, line) in &lines[range] {
                let text = RichText::new(*line).monospace();
                let text = match kind {
                    LineKind::Added => text.color(super::status_bar::ok_green(&v)),
                    LineKind::Removed => text.color(v.error_fg_color),
                    LineKind::Hunk => text.color(v.hyperlink_color),
                    LineKind::Header => text.strong(),
                    LineKind::Note => text.color(v.weak_text_color()).italics(),
                    LineKind::Context => text.color(v.text_color()),
                };
                // One line a row, never wrapped: the rows are counted at one height, and the area scrolls sideways.
                ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
            }
        },
    );
    super::style::fade_scrolled(ui, mark, &out, super::style::EDGE_FADE);
    super::style::scroll_rail(ui, &out, [true, true]);
}
