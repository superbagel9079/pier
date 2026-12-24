//! Pi's answers as Markdown, in Pier's own style: inline code in the code font and the link colour, on its own faint tint, blocks of code on a card, links as colored text (not
//! clickable: a model's answer cannot send anyone to a web page with one click). Parsing is pure and tested; drawing
//! only lays the pieces out.

use super::style::Tip;
use eframe::egui::{self, Color32, FontId, RichText, TextFormat, text::LayoutJob};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A run of text with one style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub strong: bool,
    pub em: bool,
    pub code: bool,
    pub link: bool,
}

/// One block of an answer, in reading order.
#[derive(Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    Quote(Vec<Span>),
    /// A list item: its nesting (1 = top level), its marker ("•", "3."), its text.
    Item(usize, String, Vec<Span>),
    /// A block of code: its language as the answer names it (may be empty), its text.
    Code(String, String),
    Rule,
    /// A table: its rows (the header first), each a row of cells.
    Table(Vec<Vec<Vec<Span>>>),
}

/// Splits Markdown into blocks. Works on partial text too (a streamed answer): what is open is closed at the end.
pub fn blocks(text: &str) -> Vec<Block> {
    // A byte order mark (Windows PowerShell writes one) is not text: before it, `# Title` would not be a heading.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    let mut spans: Vec<Span> = Vec::new();
    let (mut strong, mut em, mut link, mut quote) = (0, 0, 0, 0);
    let mut heading: Option<u8> = None;
    let mut code: Option<String> = None;
    let mut language = String::new();
    // One entry per open list: the next number of an ordered list, None for bullets.
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut item: Option<(usize, String)> = None;
    // The items the open lists are in, for the words that follow a nested list.
    let mut outer: Vec<Option<(usize, String)>> = Vec::new();
    // The table being read: its rows so far, and the row being read.
    let mut table: Option<Vec<Vec<Vec<Span>>>> = None;
    let mut row: Vec<Vec<Span>> = Vec::new();

    let add = |spans: &mut Vec<Span>, text: &str, code_span: bool, strong: usize, em: usize, link: usize| {
        let style = Span { text: String::new(), strong: strong > 0, em: em > 0, code: code_span, link: link > 0 };
        match spans.last_mut() {
            Some(last) if Span { text: String::new(), ..last.clone() } == style => last.text.push_str(text),
            _ => spans.push(Span { text: text.to_owned(), ..style }),
        }
    };

    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        // A block inside a list item (code, a table, a nested list): the item's words come first. Words after it go on
        // under the same item, without a marker.
        if matches!(event, Event::Rule | Event::Start(Tag::CodeBlock(_) | Tag::Table(_) | Tag::Heading { .. } | Tag::List(_)))
            && let Some((depth, marker)) = item.take()
        {
            let words = trimmed(std::mem::take(&mut spans));
            let said = !words.is_empty();
            if said || !marker.is_empty() {
                out.push(Block::Item(depth, marker, words));
            }
            item = Some((depth, String::new()));
        }
        match event {
            Event::Start(Tag::Table(_)) => table = Some(Vec::new()),
            Event::End(TagEnd::TableCell) => row.push(trimmed(std::mem::take(&mut spans))),
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let Some(rows) = &mut table {
                    rows.push(std::mem::take(&mut row));
                }
            }
            Event::End(TagEnd::Table) => out.push(Block::Table(table.take().unwrap_or_default())),
            Event::Start(Tag::Heading { level, .. }) => heading = Some(heading_number(level)),
            Event::End(TagEnd::Heading(_)) => out.push(Block::Heading(heading.take().unwrap_or(1), std::mem::take(&mut spans))),
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote -= 1,
            Event::End(TagEnd::Paragraph) if item.is_some() => add(&mut spans, "\n", false, 0, 0, 0),
            Event::End(TagEnd::Paragraph) => {
                let taken = std::mem::take(&mut spans);
                out.push(if quote > 0 { Block::Quote(taken) } else { Block::Paragraph(taken) });
            }
            Event::Start(Tag::List(start)) => {
                outer.push(item.take());
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                item = outer.pop().flatten();
            }
            Event::Start(Tag::Item) => {
                let marker = match lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => "•".to_owned(),
                };
                item = Some((lists.len(), marker));
            }
            Event::End(TagEnd::Item) => {
                let words = trimmed(std::mem::take(&mut spans));
                if let Some((depth, marker)) = item.take()
                    && !(marker.is_empty() && words.is_empty())
                {
                    out.push(Block::Item(depth, marker, words));
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                code = Some(String::new());
                // "```rust,ignore" names rust.
                language = match kind {
                    CodeBlockKind::Fenced(info) => info.split([',', ' ']).next().unwrap_or_default().to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
            }
            Event::End(TagEnd::CodeBlock) => {
                let text = code.take().unwrap_or_default().trim_end_matches('\n').to_owned();
                out.push(Block::Code(std::mem::take(&mut language), text));
            }
            Event::Start(Tag::Strong) => strong += 1,
            Event::End(TagEnd::Strong) => strong -= 1,
            Event::Start(Tag::Emphasis) => em += 1,
            Event::End(TagEnd::Emphasis) => em -= 1,
            Event::Start(Tag::Link { .. }) => link += 1,
            Event::End(TagEnd::Link) => link -= 1,
            Event::Rule => out.push(Block::Rule),
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => match &mut code {
                Some(c) => c.push_str(&t),
                None => add(&mut spans, &t, false, strong, em, link),
            },
            Event::Code(t) => add(&mut spans, &t, true, strong, em, link),
            Event::SoftBreak => add(&mut spans, " ", false, strong, em, link),
            Event::HardBreak => add(&mut spans, "\n", false, strong, em, link),
            _ => {}
        }
    }
    // A streamed answer stops anywhere: keep what is still open.
    if let Some(mut rows) = table {
        if !row.is_empty() {
            rows.push(row);
        }
        out.push(Block::Table(rows));
    } else if let Some(c) = code {
        out.push(Block::Code(language, c.trim_end_matches('\n').to_owned()));
    } else if let Some((depth, marker)) = item {
        let words = trimmed(spans);
        if !(marker.is_empty() && words.is_empty()) {
            out.push(Block::Item(depth, marker, words));
        }
    } else if !spans.is_empty() {
        out.push(Block::Paragraph(spans));
    }
    out
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        _ => 4,
    }
}

/// Without the line break a loose item's last paragraph leaves.
fn trimmed(mut spans: Vec<Span>) -> Vec<Span> {
    if let Some(last) = spans.last_mut() {
        last.text.truncate(last.text.trim_end_matches('\n').len());
    }
    spans.retain(|s| !s.text.is_empty());
    spans
}

/// Whether `c` is an emoji or a pictograph (✓ ✗ ⚠ ✨ 👍 📄 …), or what joins and tints them: Pier writes none of
/// them, the answer reads the same without. Arrows (→ ➜), stars and box drawing stay.
fn decorative(c: char) -> bool {
    matches!(u32::from(c),
        0x1F000..=0x1FAFF          // emoji, pictographs, flags, skin tones
        | 0x2600..=0x26FF          // weather, ⚠, ⚡, ☑, …
        | 0x2705 | 0x2713..=0x2718 // ✅ ✓ ✔ ✕ ✖ ✗ ✘
        | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2757 | 0x2764 | 0x2795..=0x2797
        | 0x270A..=0x270F | 0x2B50 | 0x2B55 | 0x231A | 0x231B | 0x23E9..=0x23F3 | 0x23F8..=0x23FA
        | 0x2139 | 0x203C | 0x2049
        | 0xFE0E | 0xFE0F | 0x200D | 0x20E3 | 0xE0020..=0xE007F)
}

/// `text` without its emoji and check marks, the spaces they leave behind folded into one.
fn undecorated(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut dropped = false;
    for c in text.chars() {
        if decorative(c) {
            dropped = true;
            continue;
        }
        // A space after a dropped symbol, after another space: once is enough.
        if c == ' ' && dropped && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        dropped = false;
        out.push(c);
    }
    out
}

fn root_id() -> egui::Id {
    egui::Id::NULL.with("markdown_files_root")
}

/// The project folder the answers being drawn speak of (`None` after them): their file names open the file.
pub fn set_root(ctx: &egui::Context, folder: Option<std::path::PathBuf>) {
    ctx.data_mut(|d| d.insert_temp(root_id(), folder));
}

/// How long a file name is taken as found (or not) before the disk is asked again (seconds).
const RECHECK: f64 = 2.0;

/// The project's file `code` names (`src/main.rs`, `lorem.md`, `notes.txt:12`), if it is one there.
pub(super) fn file_named(ui: &egui::Ui, code: &str) -> Option<std::path::PathBuf> {
    let root: std::path::PathBuf = ui.data(|d| d.get_temp::<Option<std::path::PathBuf>>(root_id())).flatten()?;
    let name = code.trim().trim_matches(['`', '"', '\'']);
    // A line or column after the name: `main.rs:12`, `main.rs:12:4`.
    let name = name.split_once(':').filter(|(_, at)| at.split(':').all(|n| n.chars().all(|c| c.is_ascii_digit()))).map_or(name, |(n, _)| n);
    if name.is_empty() || name.len() > 260 || name.contains(char::is_whitespace) || name.contains(['*', '?', '<', '>', '|']) {
        return None;
    }
    let now = ui.input(|i| i.time);
    let key = egui::Id::NULL.with(("markdown_file", &root, name));
    if let Some((at, found)) = ui.data(|d| d.get_temp::<(f64, Option<std::path::PathBuf>)>(key))
        && now - at < RECHECK
    {
        return found;
    }
    let path = root.join(name);
    // Inside first: it reads the name before the disk, and touching `\\host\share\x` would send the user's
    // credentials to that host just for showing the answer.
    let found = (super::files_view::inside(&root, &path) && path.is_file()).then_some(path);
    ui.data_mut(|d| d.insert_temp(key, (now, found.clone())));
    found
}

/// A label, wrapped even in a row (a list item, a quote): a narrow column (side by side) must not be widened by a
/// long line. Its file names (`files`: their characters in the text) open the file on a click.
fn label(ui: &mut egui::Ui, (job, files): (LayoutJob, Vec<(std::ops::Range<usize>, std::path::PathBuf)>)) {
    if files.is_empty() {
        ui.add(egui::Label::new(job).wrap());
        return;
    }
    let galley = ui.painter().layout_job(job.clone());
    let r = ui.add(egui::Label::new(job).wrap());
    let Some(pointer) = ui.ctx().pointer_hover_pos().filter(|_| r.hovered()) else { return };
    let at = galley.cursor_from_pos(pointer - r.rect.min).index.0;
    let Some((range, path)) = files.iter().find(|(range, _)| range.contains(&at)) else { return };
    // Underlined under the pointer, as a link; a click opens it in Pier.
    let t = super::style::theme(ui);
    let (from, to) =
        (galley.pos_from_cursor(egui::text::CCursor::new(range.start)), galley.pos_from_cursor(egui::text::CCursor::new(range.end)));
    if (from.top() - to.top()).abs() < 1.0 {
        let y = r.rect.min.y + from.bottom() - 1.0;
        ui.painter().hline(r.rect.min.x + from.left() + 2.0..=r.rect.min.x + to.left() - 2.0, y, egui::Stroke::new(1.0, t.link));
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut at = r.clone();
    at.rect = if (from.top() - to.top()).abs() < 1.0 { egui::Rect::from_min_max(from.min, to.max) } else { from };
    at.rect = at.rect.translate(r.rect.min.to_vec2());
    at.tip(format!("Open {name}"));
    // The text is selectable, so a click is told apart by hand: pressed on this name, let go there, hardly moved
    // (a selection dragged from elsewhere and let go over the name doesn't open it).
    let pressed_id = r.id.with(("file pressed", path));
    let (pressed, released, at) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.interact_pos()));
    if pressed {
        ui.data_mut(|d| d.insert_temp(pressed_id, at));
    }
    let from = if released { ui.data_mut(|d| d.remove_temp::<Option<egui::Pos2>>(pressed_id)).flatten() } else { None };
    let still = from.zip(at).is_some_and(|(a, b)| a.distance(b) < 3.0);
    if r.clicked() || still {
        super::files_view::request(ui.ctx(), path.clone(), None);
    }
}

/// Text with its styles, laid out to wrap at the available width; the file names in it (character ranges) and the
/// files they name.
fn job(
    ui: &egui::Ui,
    spans: &[Span],
    size: f32,
    base: Color32,
    strip: bool,
) -> (LayoutJob, Vec<(std::ops::Range<usize>, std::path::PathBuf)>) {
    let v = ui.visuals();
    let mut job = LayoutJob::default();
    let mut files = Vec::new();
    let mut chars = 0;
    for s in spans {
        // A file name in code opens on a click.
        let path = if s.code || s.link { file_named(ui, &s.text) } else { None };
        let font = if s.code {
            // Code words in the code font, a little smaller so they sit with the text.
            FontId::monospace(size * 0.88)
        } else if s.strong {
            FontId::new(size, super::style::bold())
        } else {
            FontId::proportional(size)
        };
        let color = if s.link || s.code {
            v.hyperlink_color
        } else if s.strong {
            v.strong_text_color()
        } else {
            base
        };
        // On its faint tint, with spaces inside it so it does not touch the letters: no-break ones (egui breaks at any other space), or a long path
        // wrapped would leave its first space alone on the line above.
        let background = if s.code { v.hyperlink_color.gamma_multiply(0.10) } else { Color32::TRANSPARENT };
        let text = if s.code {
            format!("\u{A0}{}\u{A0}", s.text)
        } else if strip {
            undecorated(&s.text)
        } else {
            s.text.clone()
        };
        let n = text.chars().count();
        if let Some(path) = path {
            files.push((chars..chars + n, path));
        }
        chars += n;
        // Answers read with air between their lines, code wrapped over several too: its tint hugs the letters
        // (vendor/epaint), and one line's stays clear of the next one's.
        let line_height = Some((size * 1.5).round());
        let expand_bg = if s.code { 1.5 } else { 0.0 };
        job.append(
            &text,
            0.0,
            TextFormat { font_id: font, color, italics: s.em, background, line_height, expand_bg, ..Default::default() },
        );
    }
    job.wrap.max_width = ui.available_width();
    super::search::mark(ui, &mut job);
    (job, files)
}
pub fn show(ui: &mut egui::Ui, text: &str) {
    let body = ui.text_style_height(&egui::TextStyle::Body);
    for (i, block) in blocks(text).iter().filter(|b| !bare(b)).enumerate() {
        if i > 0 {
            ui.add_space(body * 0.35);
        }
        draw(ui, block, true);
    }
}

/// A whole document (a file's preview): parsed once per change, each block's height kept once drawn, and only the
/// blocks in view drawn, so a long file scrolls as lightly as a short one.
#[derive(Default)]
pub struct Doc {
    /// The text's version these blocks are of, and the width their heights are at.
    version: Option<u64>,
    width: f32,
    blocks: Vec<Block>,
    heights: Vec<Option<f32>>,
}

/// Draws `text` (at `version`: a new one is parsed again) with what `doc` kept from the frames before.
pub fn show_doc(ui: &mut egui::Ui, doc: &mut Doc, text: &str, version: u64) {
    if doc.version != Some(version) {
        doc.blocks = blocks(text);
        doc.heights = vec![None; doc.blocks.len()];
        doc.version = Some(version);
    }
    let width = ui.available_width();
    if (doc.width - width).abs() > 0.5 {
        doc.heights.iter_mut().for_each(|h| *h = None); // wrapping changed
        doc.width = width;
    }
    let body = ui.text_style_height(&egui::TextStyle::Body);
    let chars_per_line = ((width / (body * 0.5)) as usize).max(20);
    let view = ui.clip_rect();
    for (i, block) in doc.blocks.iter().enumerate() {
        if i > 0 {
            ui.add_space(body * 0.35);
        }
        let top = ui.cursor().top();
        match doc.heights[i] {
            // Out of view: its place kept, nothing drawn.
            Some(h) if top + h < view.top() || top > view.bottom() => ui.add_space(h),
            // Below the view and never drawn: a guess at its height until it is.
            None if top > view.bottom() => ui.add_space(estimate(block, body, chars_per_line)),
            _ => {
                draw(ui, block, false);
                doc.heights[i] = Some(ui.cursor().top() - top);
            }
        }
    }
}

/// About how tall `block` is, before it is drawn.
fn estimate(block: &Block, row: f32, chars_per_line: usize) -> f32 {
    let lines = |spans: &[Span]| spans.iter().map(|s| s.text.len()).sum::<usize>().div_ceil(chars_per_line).max(1);
    match block {
        Block::Code(_, code) => code.lines().count().max(1) as f32 * row + 40.0,
        Block::Heading(_, spans) => lines(spans) as f32 * row * 1.35,
        Block::Paragraph(spans) | Block::Quote(spans) | Block::Item(_, _, spans) => lines(spans) as f32 * row,
        Block::Rule => row * 0.5,
        Block::Table(rows) => rows.len() as f32 * (row + 10.0) + 12.0,
    }
}

/// A paragraph of emoji only (a lone 😄): nothing left once they are dropped.
fn bare(block: &Block) -> bool {
    matches!(block, Block::Paragraph(spans) if spans.iter().all(|s| !s.code && undecorated(&s.text).trim().is_empty()))
}

/// strip: Pi's answers, drawn without emoji; a file's preview keeps its text as written.
fn draw(ui: &mut egui::Ui, block: &Block, strip: bool) {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let color = ui.visuals().text_color();
    match block {
        Block::Heading(level, spans) => {
            let scale = [1.35, 1.2, 1.08, 1.0][usize::from(*level).clamp(1, 4) - 1];
            let spans: Vec<Span> = spans.iter().map(|s| Span { strong: true, ..s.clone() }).collect();
            let job = job(ui, &spans, size * scale, ui.visuals().strong_text_color(), strip);
            label(ui, job);
        }
        Block::Paragraph(spans) => {
            let job = job(ui, spans, size, color, strip);
            label(ui, job);
        }
        Block::Quote(spans) => {
            ui.horizontal_top(|ui| {
                ui.add_space(12.0);
                let job = job(ui, spans, size, ui.visuals().weak_text_color(), strip);
                label(ui, job);
            });
        }
        Block::Item(depth, marker, spans) => {
            ui.horizontal_top(|ui| {
                ui.add_space(14.0 * *depth as f32 - 6.0);
                ui.label(RichText::new(marker).color(ui.visuals().weak_text_color()));
                let job = job(ui, spans, size, color, strip);
                label(ui, job);
            });
        }
        Block::Code(language, code) => code_block(ui, language, code),
        Block::Rule => {
            ui.separator();
        }
        Block::Table(rows) => table_block(ui, rows, strip),
    }
}

/// A table: cells split by faint lines (rows and columns), the header in bold on a faint fill, each column as wide as
/// its widest cell on one line, the widest giving way first when they do not fit (none under 80 px).
fn table_block(ui: &mut egui::Ui, rows: &[Vec<Vec<Span>>], strip: bool) {
    const PAD: egui::Vec2 = egui::vec2(10.0, 6.0);
    let t = super::style::theme(ui);
    let size = egui::TextStyle::Body.resolve(ui.style()).size * 0.94;
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let cell_spans =
        |r: usize, spans: &[Span]| -> Vec<Span> { spans.iter().map(|s| Span { strong: s.strong || r == 0, ..s.clone() }).collect() };
    // A cell that holds only a check mark or a cross keeps it: it is the answer.
    let says = |spans: &[Span]| spans.iter().any(|s| !undecorated(&s.text).trim().is_empty());
    let mut natural = vec![0.0f32; columns];
    for (r, cells) in rows.iter().enumerate() {
        for (c, spans) in cells.iter().enumerate() {
            let mut one = job(ui, &cell_spans(r, spans), size, t.fg, strip && says(spans)).0;
            one.wrap.max_width = f32::INFINITY;
            natural[c] = natural[c].max(ui.painter().layout_job(one).size().x.ceil());
        }
    }
    let room = ui.available_width() - 2.0 * PAD.x * columns as f32 - 2.0;
    let mut widths = natural.clone();
    while widths.iter().sum::<f32>() > room {
        let (widest, w) = widths.iter().copied().enumerate().fold((0, 0.0), |m, (i, w)| if w > m.1 { (i, w) } else { m });
        let fit = (room - (widths.iter().sum::<f32>() - w)).max(80.0);
        if fit >= w || w <= 80.0 {
            break;
        }
        let next = widths.iter().copied().filter(|x| *x < w).fold(0.0, f32::max);
        widths[widest] = fit.max(next).max(80.0);
    }
    // Laid out first, so each row is as tall as its tallest cell.
    let mut files = Vec::new();
    let mut blocks = Vec::new();
    let galleys: Vec<Vec<std::sync::Arc<egui::Galley>>> = rows
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            widths
                .iter()
                .enumerate()
                .map(|(c, w)| {
                    let spans = cells.get(c).map(Vec::as_slice).unwrap_or_default();
                    let (mut cell, named) = job(ui, &cell_spans(r, spans), size, ui.visuals().text_color(), strip && says(spans));
                    cell.wrap.max_width = *w;
                    files.extend(named.into_iter().map(|(range, path)| ((r, c), range, path)));
                    let galley = ui.painter().layout_job(cell.clone());
                    // Code alone in its cell, over several lines: one block behind them all rather than a strip each.
                    if galley.rows.len() > 1 && matches!(spans, [Span { code: true, .. }]) && cell.sections.len() == 1 {
                        cell.text = cell.text.trim_matches('\u{A0}').to_owned();
                        cell.sections[0].byte_range = egui::text::ByteIndex(0)..egui::text::ByteIndex(cell.text.len());
                        cell.sections[0].format.background = Color32::TRANSPARENT;
                        blocks.push((r, c));
                        return ui.painter().layout_job(cell);
                    }
                    galley
                })
                .collect()
        })
        .collect();
    let heights: Vec<f32> = galleys.iter().map(|row| row.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * PAD.y).collect();
    let width: f32 = widths.iter().map(|w| w + 2.0 * PAD.x).sum();
    egui::ScrollArea::horizontal().id_salt(ui.next_auto_id()).auto_shrink([false, true]).show(ui, |ui| {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, heights.iter().sum()), egui::Sense::click());
        let painter = ui.painter();
        // Where each cell's text starts, to find the file name under the pointer.
        let origin = |r: usize, c: usize| {
            let x: f32 = widths[..c].iter().map(|w| w + 2.0 * PAD.x).sum();
            rect.min + egui::vec2(x, heights[..r].iter().sum()) + PAD
        };
        if let Some(pointer) = response.hover_pos() {
            for ((r, c), range, path) in &files {
                let g = &galleys[*r][*c];
                let at = origin(*r, *c);
                if !g.rect.translate(at.to_vec2()).contains(pointer) {
                    continue;
                }
                let index = g.cursor_from_pos(pointer - at).index.0;
                if !range.contains(&index) {
                    continue;
                }
                let (from, to) =
                    (g.pos_from_cursor(egui::text::CCursor::new(range.start)), g.pos_from_cursor(egui::text::CCursor::new(range.end)));
                if (from.top() - to.top()).abs() < 1.0 {
                    painter.hline(at.x + from.left()..=at.x + to.left(), at.y + from.bottom() - 1.0, egui::Stroke::new(1.0, t.link));
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    super::files_view::request(ui.ctx(), path.clone(), None);
                }
            }
        }
        let line = egui::Stroke::new(1.0, t.wash(0.10));
        let r = super::style::radius(ui).min(8);
        if let Some(h) = heights.first() {
            let top = egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 };
            painter.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(width, *h)), top, t.wash(0.04));
        }
        let mut y = rect.top();
        for (i, (row, h)) in galleys.iter().zip(&heights).enumerate() {
            let mut x = rect.left();
            for (c, (g, w)) in row.iter().zip(&widths).enumerate() {
                if blocks.contains(&(i, c)) {
                    let block = g.rect.translate((egui::pos2(x, y) + PAD).to_vec2()).expand2(egui::vec2(5.0, 1.0));
                    painter.rect_filled(block, r.min(4), ui.visuals().hyperlink_color.gamma_multiply(0.10));
                }
                painter.galley(egui::pos2(x, y) + PAD, g.clone(), t.fg);
                x += w + 2.0 * PAD.x;
            }
            y += h;
            if y < rect.bottom() - 0.5 {
                painter.hline(rect.x_range(), y, line);
            }
        }
        let mut x = rect.left();
        for w in &widths[..widths.len() - 1] {
            x += w + 2.0 * PAD.x;
            painter.vline(x, rect.y_range(), line);
        }
        painter.rect_stroke(rect, r, line, egui::StrokeKind::Inside);
    });
}

/// A block of code on a card: its language and a Copy button on a bar above it, its text coloured by kind of word for
/// the languages egui knows (Rust, Python, JavaScript and TypeScript, shell, JSON, TOML, YAML, SQL, C and C++).
fn code_block(ui: &mut egui::Ui, language: &str, code: &str) {
    use egui_extras::syntax_highlighting::{CodeTheme, highlight};
    let t = super::style::theme(ui);
    let radius = super::style::radius(ui);
    // Flat: a quiet surface, no bar; its language and Copy in the top right corner, Copy under the pointer only.
    let shown = egui::Frame::new()
        .fill(t.wash(0.045))
        .corner_radius(radius)
        .inner_margin(egui::Margin { left: 12, right: 48, top: 10, bottom: 10 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let theme = CodeTheme::from_style(ui.style());
            let mut job = highlight(ui.ctx(), ui.style(), &theme, code, language);
            job.wrap.max_width = ui.available_width();
            super::search::mark(ui, &mut job);
            ui.add(egui::Label::new(job).selectable(true));
        });
    let block = shown.response.rect;
    let id = egui::Id::NULL.with(("copied", code));
    let now = ui.input(|i| i.time);
    let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 1.5);
    let hovered = ui.rect_contains_pointer(block);
    // Level with the first line of the code.
    let line = block.top() + 10.0 + ui.text_style_height(&egui::TextStyle::Monospace) / 2.0;
    let corner = egui::Rect::from_min_max(egui::pos2(block.right() - 120.0, line - 14.0), egui::pos2(block.right() - 4.0, line + 14.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if hovered || copied {
            let (icon, hint) = if copied { (super::icons::CHECK, "Copied") } else { (super::icons::COPY, "Copy") };
            if super::style::icon_button(ui, icon, hint, false).clicked() {
                ui.ctx().copy_text(code.to_owned());
                ui.data_mut(|d| d.insert_temp(id, now));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
            }
        } else if !language.is_empty() {
            ui.label(RichText::new(language).small().color(t.dim));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_in_a_list_item_comes_after_its_words() {
        let words = |b: &Block| match b {
            Block::Item(d, m, s) => format!("{d}{m}{}", plain(s)),
            Block::Code(_, c) => format!("[{c}]"),
            other => format!("{other:?}"),
        };
        let read = |text: &str| blocks(text).iter().map(words).collect::<Vec<_>>();
        assert_eq!(
            read("1. Install:\n\n   ```\n   npm i\n   ```\n\n   Then run.\n2. Next"),
            ["11.Install:", "[npm i]", "1Then run.", "12.Next"]
        );
        assert_eq!(read("1. Install:\n\n   ```\n   npm"), ["11.Install:", "[npm]"], "while it streams");
        assert_eq!(read("- one\n  - two\n- three"), ["1•one", "2•two", "1•three"]);
    }

    #[test]
    fn a_table_is_read_as_rows_of_cells() {
        let text = "| File | Branch |\n|---|---|\n| `a.txt` | pier/one |\n| b.txt | pier/two |\n\nAfter.";
        let b = blocks(text);
        let Block::Table(rows) = &b[0] else { panic!("{b:?}") };
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0][1][0].text, "Branch");
        assert!(rows[1][0][0].code);
        assert_eq!(rows[2][1][0].text, "pier/two");
        assert!(matches!(&b[1], Block::Paragraph(_)));
    }

    fn plain(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn a_byte_order_mark_does_not_hide_the_title() {
        let b = blocks("\u{feff}# Test\r\n");
        assert!(matches!(&b[0], Block::Heading(1, s) if plain(s) == "Test"));
    }

    #[test]
    fn emoji_and_check_marks_are_dropped() {
        assert_eq!(undecorated("Done! \u{2713} newfile.txt was deleted."), "Done! newfile.txt was deleted.");
        assert_eq!(
            undecorated("Voil\u{e0}! \u{1F4C4} J'ai cr\u{e9}\u{e9} le fichier \u{1F44D}\u{FE0F}"),
            "Voil\u{e0}! J'ai cr\u{e9}\u{e9} le fichier "
        );
        assert_eq!(undecorated("a \u{2192} b, x \u{279C} y"), "a \u{2192} b, x \u{279C} y");
        assert!(bare(&Block::Paragraph(vec![Span { text: "\u{1F604}".into(), ..Default::default() }])));
    }

    #[test]
    fn blocks_of_a_typical_answer() {
        let text = "# Notes\n\nSee `RELEASE.md`, **new** and *changed*.\n\n- one\n- two\n  1. nested\n\n```sh\ncargo test\n```\n\n> careful\n\n---";
        let b = blocks(text);
        assert!(matches!(&b[0], Block::Heading(1, s) if plain(s) == "Notes"));
        let Block::Paragraph(p) = &b[1] else { panic!("{:?}", b[1]) };
        assert_eq!(plain(p), "See RELEASE.md, new and changed.");
        assert!(p.iter().any(|s| s.code && s.text == "RELEASE.md"));
        assert!(p.iter().any(|s| s.strong && s.text == "new") && p.iter().any(|s| s.em && s.text == "changed"));
        assert!(matches!(&b[2], Block::Item(1, m, s) if m == "•" && plain(s) == "one"));
        assert!(matches!(&b[3], Block::Item(1, m, s) if m == "•" && plain(s) == "two"));
        assert!(matches!(&b[4], Block::Item(2, m, s) if m == "1." && plain(s) == "nested"));
        assert_eq!(b[5], Block::Code("sh".into(), "cargo test".into()));
        assert!(matches!(&b[6], Block::Quote(s) if plain(s) == "careful"));
        assert_eq!(b[7], Block::Rule);
    }

    #[test]
    fn a_streamed_answer_cut_anywhere_keeps_its_text() {
        assert!(matches!(&blocks("```rust,ignore\nfn main")[..], [Block::Code(l, c)] if l == "rust" && c == "fn main"));
        assert!(matches!(&blocks("- first\n- sec")[..], [_, Block::Item(1, _, s)] if plain(s) == "sec"));
        assert!(matches!(&blocks("Hello **wor")[..], [Block::Paragraph(s)] if plain(s) == "Hello **wor"));
        assert!(blocks("").is_empty());
    }

    #[test]
    fn ordered_lists_count_from_their_start() {
        let b = blocks("3. a\n4. b");
        assert!(matches!(&b[..], [Block::Item(1, m1, _), Block::Item(1, m2, _)] if m1 == "3." && m2 == "4."));
    }
}
