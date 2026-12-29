//! Settings' Spending page: what Pi's conversations cost, a bar a day, then the projects, the models and the
//! conversations it went to, the dearest first. The limits are settings like others, under it (`settings_page`).

use super::style::{self, Tip};
use super::{catalog, folder_name};
use eframe::egui::{self, RichText, Sense, TextStyle, pos2, vec2};
use pier::spending::{Conversation, Period, Report, Sum};
use std::path::{Path, PathBuf};

/// Rows of a list before "more".
const FIRST: usize = 5;
const ROW: f32 = 32.0;
const CHART: f32 = 110.0;

/// The page. Returns the conversation to open: its folder and its file.
pub(super) fn show(ui: &mut egui::Ui) -> Option<(PathBuf, PathBuf)> {
    let t = style::theme(ui);
    let id = egui::Id::NULL.with("spending period");
    let mut period = ui.data(|d| d.get_temp(id)).unwrap_or(Period::Month);
    style::segmented(ui, &mut period, &[(Period::Week, "7 days"), (Period::Month, "30 days"), (Period::Year, "12 months")]);
    ui.data_mut(|d| d.insert_temp(id, period));
    ui.add_space(16.0);
    // Never the user's own conversations in a test.
    let report = if cfg!(test) {
        Some(sample(period))
    } else {
        super::from_disk(ui.ctx(), ("spending", period), 5.0, move || pier::spending::report(period))
    };
    let Some(report) = report else {
        ui.label(RichText::new("Counting…").small().weak());
        return None;
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(RichText::new(dollars(report.total.cost)).heading());
        ui.label(RichText::new(tokens(report.total.tokens)).color(t.dim));
    });
    ui.add_space(12.0);
    chart(ui, &report);
    if report.conversations.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("Nothing yet: what Pi's next answers cost shows here.").small().weak());
        return None;
    }
    let all = report.total;
    list(ui, "Projects", &report.projects, all, |p| (folder_name(p), p.display().to_string()), Some(|p: &PathBuf| p.as_path()));
    list(ui, "Models", &report.models, all, |m| (if m.is_empty() { "Unknown".into() } else { catalog::label(m) }, m.clone()), None);
    let of = |c: &Conversation| (c.title.clone(), format!("Open it. {}", folder_name(&c.folder)));
    list(ui, "Conversations", &report.conversations, all, of, Some(|c: &Conversation| c.folder.as_path()))
        .map(|n| (report.conversations[n].0.folder.clone(), report.conversations[n].0.file.clone()))
}

/// A bar for each day or month, the dearest as tall as the chart; its amount under the pointer.
fn chart(ui: &mut egui::Ui, report: &Report) {
    let t = style::theme(ui);
    let small = TextStyle::Small.resolve(ui.style());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), CHART + 20.0), Sense::hover());
    let bars = egui::Rect::from_min_size(rect.min, vec2(rect.width(), CHART));
    let most = report.bars.iter().map(|b| b.1.cost).fold(0.0, f64::max);
    let step = bars.width() / report.bars.len() as f32;
    let gap = (step * 0.25).clamp(2.0, 12.0);
    ui.painter().hline(bars.x_range(), bars.bottom(), egui::Stroke::new(1.0, t.line));
    for (n, (label, sum)) in report.bars.iter().enumerate() {
        let column = egui::Rect::from_min_size(pos2(bars.left() + step * n as f32, bars.top()), vec2(step, CHART));
        let r = ui.interact(column, ui.scope_id().with(("bar", n)), Sense::hover());
        let said = format!("{label}: {}", if *sum == Sum::default() { "nothing".into() } else { amount(*sum) });
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
        let lit = style::hover_fade(ui, &r, r.hovered());
        // At least a sliver once something was paid.
        let share = if most > 0.0 { (sum.cost / most) as f32 } else { 0.0 };
        let tall = if sum.cost > 0.0 { (share * CHART).max(2.0) } else { 0.0 };
        let bar = egui::Rect::from_min_max(
            pos2(column.left() + gap / 2.0, bars.bottom() - tall),
            pos2(column.right() - gap / 2.0, bars.bottom()),
        );
        ui.painter().rect_filled(column, 0, t.wash(0.05 * lit));
        ui.painter().rect_filled(bar, style::radius(ui).min(2), t.accent.gamma_multiply(0.55 + 0.35 * lit));
        r.tip(said);
    }
    // The first and the last say what the bars are.
    let ends = [(report.bars.first(), egui::Align2::LEFT_TOP, bars.left()), (report.bars.last(), egui::Align2::RIGHT_TOP, bars.right())];
    for (bar, align, x) in ends {
        ui.painter().text(pos2(x, bars.bottom() + 5.0), align, bar.map_or("", |b| &b.0), small.clone(), t.dim);
    }
}

/// `rows` under `title`, each on a ground as long as its share of `all`. `of`: a row's name, and what it says under the
/// pointer; `mark`: the project it is of. Returns the row clicked; those of the conversations open them.
fn list<T>(
    ui: &mut egui::Ui,
    title: &str,
    rows: &[(T, Sum)],
    all: Sum,
    of: impl Fn(&T) -> (String, String),
    mark: Option<fn(&T) -> &Path>,
) -> Option<usize> {
    let t = style::theme(ui);
    let opens = title == "Conversations";
    style::section(ui, title, true);
    ui.add_space(4.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    let more = egui::Id::NULL.with(("spending more", title));
    let whole = ui.data(|d| d.get_temp(more)).unwrap_or(false);
    let shown = if whole { rows.len() } else { FIRST };
    let (body, small) = (TextStyle::Body.resolve(ui.style()), TextStyle::Small.resolve(ui.style()));
    let mut clicked = None;
    for (n, (row, sum)) in rows.iter().enumerate().take(shown) {
        let (name, help) = of(row);
        let sense = if opens { Sense::click() } else { Sense::hover() };
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
        let role = if opens { egui::Role::Button } else { egui::Role::Label };
        r.widget_info(|| egui::WidgetInfo::labeled(role, true, format!("{name}, {}", amount(*sum))));
        let lit = style::hover_fade(ui, &r, r.hovered());
        // By tokens where nothing has a price: a subscription's or this computer's models.
        let share = if all.cost > 0.0 { sum.cost / all.cost } else { sum.tokens as f64 / all.tokens.max(1) as f64 };
        let ground = egui::Rect::from_min_size(rect.min, vec2(rect.width() * share as f32, ROW));
        ui.painter().rect_filled(ground, style::radius(ui), t.wash(0.07));
        ui.painter().rect_filled(rect, style::radius(ui), t.wash(0.04 * lit));
        let right = |text: String, font: &egui::FontId, color, x: f32| {
            let g = ui.painter().layout_no_wrap(text, font.clone(), color);
            let left = x - g.size().x;
            ui.painter().galley(pos2(left, rect.center().y - g.size().y / 2.0), g, color);
            left
        };
        let cost = right(dollars(sum.cost), &body, t.fg, rect.right() - 8.0);
        // One edge for the amounts before it, whatever their own length.
        let mut left = cost.min(rect.right() - 72.0) - 12.0;
        // The name first: a narrow page has the tokens under the pointer only.
        if rect.width() >= 300.0 {
            left = right(tokens(sum.tokens), &small, t.dim, left);
        }
        let mut x = rect.left() + 10.0;
        if let Some(mark) = mark {
            let at = egui::Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(16.0, 16.0));
            style::paint_folder_mark(ui.painter(), at, mark(row), style::radius(ui).min(4));
            x += 26.0;
        }
        let name = style::faded(ui, &name, body.clone(), t.fg, (left - 16.0 - x).max(40.0));
        ui.painter().galley(pos2(x, rect.center().y - name.size().y / 2.0), name, t.fg);
        style::focus_ring(ui, &r, rect);
        let r = if opens { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r };
        if r.tip(format!("{help}\n{}", tokens(sum.tokens))).clicked() {
            clicked = Some(n);
        }
    }
    if rows.len() > FIRST {
        ui.add_space(2.0);
        let label = if whole { "Show fewer".to_owned() } else { format!("{} more", rows.len() - FIRST) };
        if ui.add(egui::Button::new(RichText::new(label).small().color(t.dim)).frame_when_inactive(false)).clicked() {
            ui.data_mut(|d| d.insert_temp(more, !whole));
        }
    }
    clicked
}

fn amount(sum: Sum) -> String {
    format!("{}, {}", dollars(sum.cost), tokens(sum.tokens))
}

pub(super) fn dollars(cost: f64) -> String {
    match cost {
        c if c <= 0.0 => "$0".into(),
        c if c < 0.01 => "< $0.01".into(),
        c => format!("${c:.2}"),
    }
}

/// "840 tokens", "324k tokens", "2.5M tokens".
fn tokens(n: u64) -> String {
    match n {
        0..1000 => pier::text::count(n as usize, "token"),
        1000..999_500 => format!("{:.0}k tokens", n as f64 / 1e3),
        _ => format!("{:.1}M tokens", n as f64 / 1e6),
    }
}

/// Made-up amounts, for the tests and the pictures.
fn sample(period: Period) -> Report {
    let sum = |cost: f64| Sum { cost, tokens: (cost * 1_900_000.0) as u64 };
    let count = match period {
        Period::Week => 7,
        Period::Month => 30,
        Period::Year => 12,
    };
    let bars: Vec<_> =
        (0..count).map(|n| (format!("Day {}", n + 1), sum(f64::from(n * 7 % 11) * 0.21 * f64::from(u8::from(n % 6 != 2))))).collect();
    let total = sum(bars.iter().map(|b| b.1.cost).sum());
    let folder = |name: &str| PathBuf::from("C:/projects").join(name);
    let of = |title: &str, name: &str, share: f64| {
        (Conversation { file: folder(name).join("a.jsonl"), folder: folder(name), title: title.into() }, sum(total.cost * share))
    };
    Report {
        total,
        bars,
        projects: vec![
            (folder("shop"), sum(total.cost * 0.62)),
            (folder("blog"), sum(total.cost * 0.3)),
            (folder("notes"), sum(total.cost * 0.08)),
        ],
        models: vec![
            ("anthropic/claude-opus-5-5".into(), sum(total.cost * 0.7)),
            ("anthropic/claude-haiku-5-5".into(), sum(total.cost * 0.3)),
            ("local/qwen".into(), Sum { cost: 0.0, tokens: 48_000 }),
        ],
        conversations: vec![
            of("Move the cart to the new payment page", "shop", 0.41),
            of("Why does the login fail on Safari?", "shop", 0.21),
            of("Rewrite the home page, with the pictures on the left and the text under them on a phone", "blog", 0.18),
            of("Add a dark theme", "blog", 0.12),
            of("Sort the notes by date", "notes", 0.05),
            of("Rename the export", "notes", 0.03),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_conversation_is_opened_from_its_row_and_a_short_list_opens_whole() {
        let opened = std::rc::Rc::new(std::cell::RefCell::new(None));
        let to = opened.clone();
        let mut h = egui_kittest::Harness::builder().with_size([700.0, 1000.0]).build_ui(move |ui| {
            if let Some((folder, _)) = style::fonts_ready(ui).then(|| show(ui)).flatten() {
                *to.borrow_mut() = Some(folder);
            }
        });
        h.run_steps(5);
        assert_eq!(h.query_all_by_label_contains("Rename the export").count(), 0);
        h.get_by_label("1 more").click();
        h.run_steps(3);
        h.get_by_label_contains("Rename the export").click();
        h.run_steps(3);
        assert_eq!(*opened.borrow(), Some(PathBuf::from("C:/projects").join("notes")));
    }

    #[test]
    fn amounts_are_short() {
        assert_eq!([0.0, 0.004, 1.239].map(dollars), ["$0", "< $0.01", "$1.24"]);
        assert_eq!([1, 840, 12_400, 999_900].map(tokens), ["1 token", "840 tokens", "12k tokens", "1.0M tokens"]);
    }
}
