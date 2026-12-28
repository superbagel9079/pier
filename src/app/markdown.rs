//! Pi's answers as Markdown, in Pier's own style: inline code in the code font and the link colour, on its own faint
//! tint, blocks of code on a card, links as colored text. A click opens a project's file, or a page of this computer in
//! Pier's browser; any other address takes a right click, so an answer cannot send anyone to a web page with one click.
//! Parsing is pure and tested; drawing only lays the pieces out.

use super::style::Tip;
use eframe::egui::{self, Color32, FontId, RichText, TextFormat, text::LayoutJob, text_selection::LabelSelectionState};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::borrow::Cow;
use std::sync::Arc;

/// A run of text with one style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub strong: bool,
    pub em: bool,
    pub code: bool,
    /// The address it leads to.
    pub link: Option<String>,
}

/// One block of an answer, in reading order.
#[derive(Clone, Debug, PartialEq)]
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

/// The text of an answer still being written, without the marks whose meaning is not there yet: they would show as they
/// are, or make a title of the line above, until the next words come. A `**` or a backtick left open is closed, a link
/// shows its words only.
pub fn settled(text: &str) -> Cow<'_, str> {
    let in_code = text.lines().filter(|l| l.trim_start().starts_with("```")).count() % 2 == 1;
    if in_code {
        return Cow::Borrowed(text);
    }
    // A table is one once the line under its header is written.
    let table = text.lines().rev().take_while(|l| l.starts_with('|')).count();
    if table == 1 || (table == 2 && !text.ends_with('\n')) {
        let shown: usize = text.split_inclusive('\n').rev().take(table).map(str::len).sum();
        return Cow::Borrowed(&text[..text.len() - shown]);
    }
    let start = text.rfind('\n').map_or(0, |n| n + 1);
    let line = &text[start..];
    let (mut strong, mut code) = (None, None);
    // A link's `[`, and its `](` once there.
    let mut link: Option<(usize, Option<usize>)> = None;
    let mut marks = line.char_indices().peekable();
    while let Some((at, c)) = marks.next() {
        match c {
            // An address is not read.
            _ if link.is_some_and(|l| l.1.is_some()) => {
                if c == ')' {
                    link = None;
                }
            }
            '\\' if code.is_none() => _ = marks.next(),
            '`' => code = if code.is_some() { None } else { Some(at) },
            '*' if code.is_none() && marks.next_if(|(_, next)| *next == '*').is_some() => {
                strong = if strong.is_some() { None } else { Some(at) };
            }
            // `[0, 1)`: closed without having been opened, it is no link's.
            ')' if link.is_some_and(|(from, _)| !line[from..at].contains('(')) => link = None,
            '[' if code.is_none() => {
                let starts = line[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || "(*".contains(c));
                link = starts.then_some((at, None));
            }
            ']' if code.is_none() => {
                // Its `(` is there, or may be the next letter.
                let address = marks.next_if(|(_, next)| *next == '(').is_some() || marks.peek().is_none();
                link = link.filter(|_| address).map(|(from, _)| (from, Some(at)));
            }
            _ => {}
        }
    }
    let mut line = line.to_owned();
    if let Some((from, to)) = link {
        line.truncate(to.unwrap_or(line.len()));
        line.remove(from);
        for open in [&mut code, &mut strong] {
            *open = open.map(|at: usize| if at > from { at - 1 } else { at });
        }
    }
    // Half of an opening one.
    if line.ends_with(" *") {
        line.truncate(line.len() - 2);
    }
    for (open, mark) in [(code, "`"), (strong, "**")] {
        let Some(open) = open else { continue };
        // Half of the closing one may be there; and neither closes after a space.
        line.truncate(line.trim_end().len());
        if mark == "**" && line.len() > open + 2 && line.ends_with('*') {
            line.pop();
        }
        if line[open..].len() <= mark.len() { line.truncate(open) } else { line.push_str(mark) }
    }
    if line.chars().all(|c| "-=*#`|+. 0123456789".contains(c)) {
        return Cow::Borrowed(&text[..start]);
    }
    Cow::Owned(text[..start].to_owned() + &line)
}

/// Splits Markdown into blocks. Works on partial text too (a streamed answer): what is open is closed at the end.
pub fn blocks(text: &str) -> Vec<Block> {
    // A byte order mark (Windows PowerShell writes one) is not text: before it, `# Title` would not be a heading.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    let mut spans: Vec<Span> = Vec::new();
    let (mut strong, mut em, mut quote) = (0, 0, 0);
    let mut link: Option<String> = None;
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

    let add = |spans: &mut Vec<Span>, text: &str, code_span: bool, strong: usize, em: usize, link: &Option<String>| {
        let style = Span { text: String::new(), strong: strong > 0, em: em > 0, code: code_span, link: link.clone() };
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
            Event::End(TagEnd::Paragraph | TagEnd::HtmlBlock) if item.is_some() => add(&mut spans, "\n", false, 0, 0, &None),
            Event::End(TagEnd::Paragraph | TagEnd::HtmlBlock) => {
                let taken = trimmed(std::mem::take(&mut spans));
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
            Event::Start(Tag::Link { dest_url, .. }) => link = Some(dest_url.into_string()),
            Event::End(TagEnd::Link) => link = None,
            Event::Rule => out.push(Block::Rule),
            Event::Html(t) | Event::InlineHtml(t) if is_break(&t) => {
                add(&mut spans, if table.is_some() { CELL_BREAK } else { "\n" }, false, strong, em, &link);
            }
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => match &mut code {
                Some(c) => c.push_str(&t),
                None => add(&mut spans, &t, false, strong, em, &link),
            },
            Event::Code(t) => add(&mut spans, &t, true, strong, em, &link),
            Event::SoftBreak => add(&mut spans, " ", false, strong, em, &link),
            Event::HardBreak => add(&mut spans, "\n", false, strong, em, &link),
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

/// The blocks of a file: the settings on top of it (`---`, `title: …`, `---`) are not its text. Alone, they are shown.
fn blocks_of_file(text: &str) -> Vec<Block> {
    let whole = text.trim_start_matches('\u{feff}').trim_start();
    let rest = pier::document::source::look(text).1;
    if rest.len() == whole.len() {
        blocks(text)
    } else if rest.trim().is_empty() {
        vec![Block::Code("yaml".into(), whole.trim_end().into())]
    } else {
        blocks(rest)
    }
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        _ => 4,
    }
}

/// `<br>`, as models write it for two lines in a table's cell.
fn is_break(html: &str) -> bool {
    matches!(html.trim_end().replace(' ', "").to_ascii_lowercase().as_str(), "<br>" | "<br/>")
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

/// A file and the line named with it, if any.
pub(super) type FileLine = (std::path::PathBuf, Option<usize>);

/// `name` without the lines written after it, and the first of them: `main.rs:12`, `main.rs:12:4`, `main.rs:12-20`.
fn split_line(name: &str) -> (&str, Option<usize>) {
    let lines = |at: &str| at.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | '-' | '–'));
    // The first colon with only numbers after it: `C:/a.rs:12` has another one before.
    match name.match_indices(':').find(|(i, _)| lines(&name[i + 1..])) {
        Some((i, _)) => (&name[..i], name[i + 1..].split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok())),
        None => (name, None),
    }
}

/// The project's file `code` names (`src/main.rs`, `lorem.md`, `notes.txt:12`), if it is one there.
pub(super) fn file_named(ui: &egui::Ui, code: &str) -> Option<FileLine> {
    let root: std::path::PathBuf = ui.data(|d| d.get_temp::<Option<std::path::PathBuf>>(root_id())).flatten()?;
    let (name, line) = split_line(code.trim().trim_matches(['`', '"', '\'']));
    if name.is_empty() || name.len() > 260 || name.contains(char::is_whitespace) || name.contains(['*', '?', '<', '>', '|']) {
        return None;
    }
    let now = ui.input(|i| i.time);
    let key = egui::Id::NULL.with(("markdown_file", &root, name));
    // Known ones are asked again one a frame: each takes a tenth of a millisecond, and an answer can name dozens.
    let asked = egui::Id::NULL.with("markdown_file asked");
    let pass = ui.ctx().cumulative_pass_nr();
    if let Some((at, found)) = ui.data(|d| d.get_temp::<(f64, Option<std::path::PathBuf>)>(key))
        && (now - at < RECHECK || ui.data(|d| d.get_temp(asked)) == Some(pass))
    {
        return found.map(|path| (path, line));
    }
    ui.data_mut(|d| d.insert_temp(asked, pass));
    let path = root.join(name);
    // Inside first: it reads the name before the disk, and touching `\\host\share\x` would send the user's
    // credentials to that host just for showing the answer.
    let found = (super::files_view::inside(&root, &path) && path.is_file()).then_some(path);
    ui.data_mut(|d| d.insert_temp(key, (now, found.clone())));
    found.map(|path| (path, line))
}

/// What a piece of an answer leads to.
#[derive(Debug, Clone, PartialEq, Hash)]
enum Target {
    File(FileLine),
    Address(String),
}

/// The targets in a text, by their characters.
type Targets = Vec<(std::ops::Range<usize>, Target)>;

fn is_web(address: &str) -> bool {
    address.starts_with("http://") || address.starts_with("https://")
}

/// `address` without the punctuation after it, nor a closing bracket it did not open.
fn unpunctuated(address: &str) -> &str {
    let mut out = address;
    loop {
        out = out.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']);
        let extra = |open, close| out.ends_with(close) && out.matches(close).count() > out.matches(open).count();
        if !extra('(', ')') && !extra('[', ']') {
            return out;
        }
        out = &out[..out.len() - 1];
    }
}

/// The first web address written as such in `text` (its bytes), without the punctuation that ends the sentence.
fn bare_address(text: &str) -> Option<std::ops::Range<usize>> {
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|i| from + i) {
        let word = &text[at..];
        let word = &word[..word.find(|c: char| c.is_whitespace() || "<>\"`".contains(c)).unwrap_or(word.len())];
        let address = unpunctuated(word);
        if is_web(address) && !address.ends_with("//") {
            return Some(at..at + address.len());
        }
        from = at + "http".len();
    }
    None
}

/// `span` with the addresses written in it as links: a whole word of code, or pieces of the text.
fn linked(span: &Span) -> Vec<Span> {
    let mut out = Vec::new();
    let mut rest = span.text.as_str();
    while span.link.is_none()
        && let Some(at) = bare_address(rest)
        && (!span.code || at == (0..rest.len()))
    {
        let address = rest[at.clone()].to_owned();
        out.push(Span { text: rest[..at.start].to_owned(), ..span.clone() });
        out.push(Span { text: address.clone(), link: Some(address), ..span.clone() });
        rest = &rest[at.end..];
    }
    out.push(Span { text: rest.to_owned(), ..span.clone() });
    out.retain(|s| !s.text.is_empty());
    out
}

/// A label, wrapped even in a row (a list item, a quote): a narrow column (side by side) must not be widened by a
/// long line. Its `targets` answer to the pointer.
fn label(ui: &mut egui::Ui, (job, targets): (LayoutJob, Targets)) {
    if targets.is_empty() {
        ui.add(egui::Label::new(job).wrap());
        return;
    }
    let galley = ui.painter().layout_job(job.clone());
    let r = ui.add(egui::Label::new(job).wrap());
    open_targets(ui, &r, r.rect.min, &galley, &targets);
}

/// The file name or address under the pointer in a text drawn at `origin` (`r`, its response): underlined, and opened by
/// a click (a file, a page of this computer) or from its right-click menu (any address).
fn open_targets(ui: &egui::Ui, r: &egui::Response, origin: egui::Pos2, galley: &egui::Galley, targets: &Targets) {
    let under = target_under(ui, r, origin, galley, targets);
    let menu_id = r.id.with("address menu");
    if r.secondary_clicked() {
        let address = under.and_then(|t| if let Target::Address(a) = t { Some(a.clone()) } else { None });
        ui.data_mut(|d| d.insert_temp(menu_id, address));
    }
    if let Some(address) = ui.data(|d| d.get_temp::<Option<String>>(menu_id)).flatten() {
        address_menu(ui, r, &address);
    }
}

fn address_menu(ui: &egui::Ui, r: &egui::Response, address: &str) {
    super::menu::context(ui, r, 220.0, |ui| {
        if super::browser::allowed(address).is_ok()
            && super::menu::Item::new("Open in Pier's browser").icon(super::icons::GLOBE).show(ui).clicked()
        {
            super::browser::request(ui.ctx(), address);
            ui.close();
        }
        if super::menu::Item::new("Copy address").icon(super::icons::COPY).show(ui).clicked() {
            ui.ctx().copy_text(address.to_owned());
            ui.close();
        }
    });
}

/// The target under the pointer, underlined, its tip shown, opened if it was just clicked.
fn target_under<'a>(
    ui: &egui::Ui,
    r: &egui::Response,
    origin: egui::Pos2,
    galley: &egui::Galley,
    targets: &'a Targets,
) -> Option<&'a Target> {
    let pointer = ui.ctx().pointer_hover_pos().filter(|_| r.hovered())?;
    if !galley.rect.translate(origin.to_vec2()).contains(pointer) {
        return None; // beside the text, in its cell
    }
    let at = galley.cursor_from_pos(pointer - origin).index.0;
    let (range, target) = targets.iter().find(|(range, _)| range.contains(&at))?;
    let t = super::style::theme(ui);
    let (from, to) =
        (galley.pos_from_cursor(egui::text::CCursor::new(range.start)), galley.pos_from_cursor(egui::text::CCursor::new(range.end)));
    if (from.top() - to.top()).abs() < 1.0 {
        let y = origin.y + from.bottom() - 1.0;
        ui.painter().hline(origin.x + from.left() + 2.0..=origin.x + to.left() - 2.0, y, egui::Stroke::new(1.0, t.link));
    }
    // The address itself: a link's words can say another one.
    let (opens, tip) = match target {
        Target::File((path, _)) => (true, format!("Open {}", path.file_name().unwrap_or_default().to_string_lossy())),
        Target::Address(a) if super::browser::is_local(a) => (true, format!("Open {a}")),
        Target::Address(a) if super::browser::allowed(a).is_ok() => (false, format!("{a}\nRight click to open or copy it")),
        Target::Address(a) => (false, format!("{a}\nRight click to copy it")),
    };
    let mut at = r.clone();
    at.rect = if (from.top() - to.top()).abs() < 1.0 { egui::Rect::from_min_max(from.min, to.max) } else { from };
    at.rect = at.rect.translate(origin.to_vec2());
    at.tip(tip);
    if !opens {
        return Some(target);
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    // The text is selectable, so a click is told apart by hand: pressed on this name, let go there, hardly moved
    // (a selection dragged from elsewhere and let go over the name doesn't open it).
    let pressed_id = r.id.with(("target pressed", target));
    let (pressed, released, at) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.interact_pos()));
    if pressed {
        ui.data_mut(|d| d.insert_temp(pressed_id, at));
    }
    let from = if released { ui.data_mut(|d| d.remove_temp::<Option<egui::Pos2>>(pressed_id)).flatten() } else { None };
    let still = from.zip(at).is_some_and(|(a, b)| a.distance(b) < 3.0);
    if r.clicked() || still {
        match target {
            Target::File((path, line)) => super::files_view::request_line(ui.ctx(), path.clone(), *line),
            Target::Address(address) => super::browser::request(ui.ctx(), address),
        }
    }
    Some(target)
}

/// Around a code word: a no-break space (its tint does not touch the letters), marked as Pier's by a word joiner, which
/// shows nothing. Neither is in what is copied.
const BEFORE_CODE: &str = "\u{A0}\u{2060}";
const AFTER_CODE: &str = "\u{2060}\u{A0}";
/// A line break in a table's cell, marked the same way. Copied, a space: a new line would cut the row.
const CELL_BREAK: &str = "\u{2060}\n";
/// At the end of a table's cell and of its row; they show nothing either. Copied, a tab and a new line.
const CELL_END: char = '\u{2063}';
const ROW_END: char = '\u{2064}';

/// Selected text as it is copied: without what Pier adds to show it, a table's cells apart by tabs, a row on a line (as
/// spreadsheets and documents take them).
fn copied(text: &str) -> String {
    let text = text.replace(CELL_BREAK, " ").replace(BEFORE_CODE, "").replace(AFTER_CODE, "").replace('\u{2060}', "");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find([CELL_END, ROW_END]) {
        out.push_str(&rest[..at]);
        // What egui put between two labels goes: a space, or new lines.
        rest = if rest[at..].starts_with(CELL_END) {
            out.push('\t');
            let after = &rest[at + CELL_END.len_utf8()..];
            after.strip_prefix(' ').unwrap_or(after)
        } else {
            out.push('\n');
            rest[at + ROW_END.len_utf8()..].trim_start_matches('\n')
        };
    }
    out + rest
}

/// Cleans what is copied from the page (`copied`), wherever it was selected.
pub struct CleanCopy;

impl egui::Plugin for CleanCopy {
    fn debug_name(&self) -> &'static str {
        "CleanCopy"
    }

    fn output_hook(&mut self, _: &egui::Context, output: &mut egui::FullOutput) {
        for command in &mut output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command
                && text.contains(['\u{2060}', CELL_END, ROW_END])
            {
                *text = copied(text);
            }
        }
    }
}

/// The height of an answer's line, for text of `size`.
fn line_height(size: f32) -> f32 {
    (size * 1.5).round()
}

/// Text with its styles, laid out to wrap at the available width, and the files and addresses in it.
fn job(ui: &egui::Ui, spans: &[Span], size: f32, base: Color32, strip: bool) -> (LayoutJob, Targets) {
    let v = ui.visuals();
    let mut job = LayoutJob::default();
    let mut targets: Targets = Vec::new();
    let mut chars = 0;
    for s in spans.iter().flat_map(linked) {
        let target = match &s.link {
            Some(address) if is_web(address) => Some(Target::Address(address.clone())),
            // The file it leads to, else the one its words name (`[main.rs](src/main.rs#L12)`), else the address, to
            // show and copy; not `#usage`, a place in the same text.
            Some(address) => file_named(ui, address)
                .or_else(|| file_named(ui, &s.text))
                .map(Target::File)
                .or_else(|| (!address.is_empty() && !address.starts_with('#')).then(|| Target::Address(address.clone()))),
            None if s.code => file_named(ui, &s.text).map(Target::File),
            None => None,
        };
        let font = if s.code {
            // Code words in the code font, a little smaller so they sit with the text.
            FontId::monospace(size * 0.88)
        } else if s.strong {
            FontId::new(size, super::style::bold())
        } else {
            FontId::proportional(size)
        };
        let color = if s.link.is_some() || s.code {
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
            format!("{BEFORE_CODE}{}{AFTER_CODE}", s.text)
        } else if strip {
            undecorated(&s.text)
        } else {
            s.text.clone()
        };
        let n = text.chars().count();
        match (target, targets.last_mut()) {
            // A link in several styles is one.
            (Some(target), Some((range, last))) if *last == target && range.end == chars => range.end += n,
            (Some(target), _) => targets.push((chars..chars + n, target)),
            (None, _) => {}
        }
        chars += n;
        // Answers read with air between their lines, code wrapped over several too: its tint hugs the letters
        // (vendor/epaint), and one line's stays clear of the next one's.
        let line_height = Some(line_height(size));
        let expand_bg = if s.code { 1.5 } else { 0.0 };
        job.append(
            &text,
            0.0,
            TextFormat { font_id: font, color, italics: s.em, background, line_height, expand_bg, ..Default::default() },
        );
    }
    job.wrap.max_width = ui.available_width();
    super::search::mark(ui, &mut job);
    (job, targets)
}

/// The space over `block`, more than the usual one between two widgets: a list holds together, and to what announces it;
/// in a file, a title is closer to its own text than to what comes before.
fn space_between(ui: &mut egui::Ui, above: Option<&Block>, block: &Block, answer: bool) {
    let item = |b: &Block| matches!(b, Block::Item(..));
    let title = |b: &Block| matches!(b, Block::Heading(..));
    match above {
        None => {}
        Some(above) if item(above) && item(block) => {}
        Some(_) if item(block) => ui.add_space(super::style::space::XXS),
        Some(above) if !answer && title(block) && !title(above) => ui.add_space(ui.text_style_height(&egui::TextStyle::Body)),
        Some(_) => ui.add_space(ui.text_style_height(&egui::TextStyle::Body) * 0.35),
    }
}

/// An answer or a whole document (a file's preview): parsed once per change, each block's height kept once drawn, and
/// only the blocks in view drawn, so a long one costs no more than a short one.
#[derive(Clone, Default)]
pub struct Doc {
    /// The text's version these blocks are of, and what their heights are at: width and line height, fonts.
    version: Option<u64>,
    size: egui::Vec2,
    fonts: u64,
    blocks: Vec<Block>,
    heights: Vec<Option<f32>>,
}

/// Draws one of Pi's answers, without emoji, with what `doc` kept from the frames before.
pub fn show(ui: &mut egui::Ui, doc: &mut Doc, text: &str) {
    show_blocks(ui, doc, text, egui::Id::unique(text).value(), true);
}

/// Draws a file's `text` (at `version`: a new one is parsed again), as written.
pub fn show_doc(ui: &mut egui::Ui, doc: &mut Doc, text: &str, version: u64) {
    show_blocks(ui, doc, text, version, false);
}

fn show_blocks(ui: &mut egui::Ui, doc: &mut Doc, text: &str, version: u64, answer: bool) {
    if doc.version != Some(version) {
        let mut new = if answer { blocks(text) } else { blocks_of_file(text) };
        new.retain(|b| !(answer && bare(b)));
        // An answer grows at its end: what is above keeps its heights.
        let same = doc.blocks.iter().zip(&new).take_while(|(old, new)| old == new).count();
        doc.heights.truncate(same);
        doc.heights.resize(new.len(), None);
        doc.blocks = new;
        doc.version = Some(version);
    }
    let body = ui.text_style_height(&egui::TextStyle::Body);
    let size = egui::vec2(ui.available_width(), body);
    let fonts = super::style::fonts_set(ui.ctx());
    if (doc.size - size).abs().max_elem() > 0.5 || doc.fonts != fonts {
        doc.heights.fill(None); // wrapping changed
        (doc.size, doc.fonts) = (size, fonts);
    }
    let chars_per_line = ((size.x / (body * 0.5)) as usize).max(20);
    let view = ui.clip_rect();
    // Out of sight too in an answer, whose lines go up by themselves, what would close or be forgotten if it were not
    // drawn: a link's menu, cells selected in a table (egui forgets other text by itself once it is out of sight).
    let menu = egui::Popup::is_any_open(ui.ctx());
    let selected = ui.ctx().plugin::<LabelSelectionState>().lock().has_selection();
    let gap = ui.spacing().item_spacing.y;
    for (i, block) in doc.blocks.iter().enumerate() {
        space_between(ui, i.checked_sub(1).map(|above| &doc.blocks[above]), block, answer);
        let top = ui.cursor().top();
        let room = match doc.heights[i] {
            Some(_) if answer && (menu || (selected && matches!(block, Block::Table(_)))) => None,
            Some(h) => (top + h < view.top() || top > view.bottom()).then_some(h),
            // Below the view and never drawn: a guess at its height until it is. An answer's is drawn once instead: the
            // conversation follows its end, which must not move.
            None => (!answer && top > view.bottom()).then(|| estimate(block, body, chars_per_line)),
        };
        if let Some(h) = room {
            // Its place kept, as one widget with the gap after it, nothing drawn. As one too when it is drawn: the ids of
            // the blocks after it stay the same, and the text selected there stays so.
            ui.allocate_space(egui::vec2(0.0, (h - gap).max(0.0)));
        } else {
            ui.push_id(i, |ui| draw(ui, block, answer));
            doc.heights[i] = Some(ui.cursor().top() - top);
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
            // A file is a page: its titles are told apart at a glance.
            let scales = if strip { [1.35, 1.2, 1.08, 1.0] } else { [1.8, 1.45, 1.15, 1.0] };
            let scale = scales[usize::from(*level).clamp(1, 4) - 1];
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
                // On a line as tall as its text's (`job`): level with it at every size.
                let marker = RichText::new(marker).size(size).line_height(Some(line_height(size)));
                ui.label(marker.color(ui.visuals().weak_text_color()));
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
    let mut targets = Vec::new(); // a cell's each, row by row
    let mut blocks = Vec::new();
    let end_format = TextFormat { font_id: FontId::proportional(size), line_height: Some(line_height(size)), ..Default::default() };
    let galleys: Vec<Vec<Arc<egui::Galley>>> = rows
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
                    targets.push(named);
                    let galley = ui.painter().layout_job(cell.clone());
                    // Code alone in its cell, over several lines: one block behind them all rather than a strip each.
                    if galley.rows.len() > 1 && matches!(spans, [Span { code: true, .. }]) && cell.sections.len() == 1 {
                        cell.text = cell.text.trim_start_matches(BEFORE_CODE).trim_end_matches(AFTER_CODE).to_owned();
                        cell.sections[0].byte_range = egui::text::ByteIndex(0)..egui::text::ByteIndex(cell.text.len());
                        cell.sections[0].format.background = Color32::TRANSPARENT;
                        blocks.push((r, c));
                    }
                    let end = if c + 1 < columns { CELL_END } else { ROW_END };
                    if r + 1 < rows.len() || c + 1 < columns {
                        cell.append(end.encode_utf8(&mut [0; 4]), 0.0, end_format.clone());
                    }
                    ui.painter().layout_job(cell)
                })
                .collect()
        })
        .collect();
    let heights: Vec<f32> = galleys.iter().map(|row| row.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * PAD.y).collect();
    let width: f32 = widths.iter().map(|w| w + 2.0 * PAD.x).sum();
    egui::ScrollArea::horizontal().id_salt(ui.next_auto_id()).auto_shrink([false, true]).show(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, heights.iter().sum()), egui::Sense::hover());
        let painter = ui.painter();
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
                // A label of its own, as egui's: a selection goes from the words above the table through its cells.
                let origin = egui::pos2(x, y) + PAD;
                let cell = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w + 2.0 * PAD.x, *h));
                let response = ui.interact(cell, ui.scope_id().with((i, c)), egui::Sense::click_and_drag() - egui::Sense::FOCUSABLE);
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, copied(g.text()).trim()));
                LabelSelectionState::label_text_selection(ui, &response, origin, g.clone(), t.fg, egui::Stroke::NONE);
                open_targets(ui, &response, origin, g, &targets[i * columns + c]);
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
        let text = || {
            let row = |row: &Vec<Arc<egui::Galley>>| row.iter().map(|g| g.text()).collect::<String>();
            copied(&galleys.iter().map(row).collect::<String>())
        };
        let shown = rect.intersect(ui.clip_rect());
        if ui.rect_contains_pointer(shown) || just_copied(ui, ui.scope_id()) {
            // Over the header's end, on a ground: its words do not run under the icon.
            let button =
                egui::Rect::from_center_size(egui::pos2(shown.right() - 18.0, shown.top() + heights[0] / 2.0), egui::vec2(28.0, 28.0));
            painter.rect_filled(button, super::style::radius(ui), t.card);
            copy_button(&mut ui.new_child(egui::UiBuilder::new().max_rect(button)), ui.scope_id(), text);
        }
    });
}

/// Whether `copy_button` `id` was pressed a moment ago: it says so meanwhile.
fn just_copied(ui: &egui::Ui, id: egui::Id) -> bool {
    let now = ui.input(|i| i.time);
    ui.data(|d| d.get_temp::<f64>(id.with("copied"))).is_some_and(|at| now - at < 1.5)
}

/// The button that copies `text`.
fn copy_button(ui: &mut egui::Ui, id: egui::Id, text: impl FnOnce() -> String) {
    let (icon, hint) = if just_copied(ui, id) { (super::icons::CHECK, "Copied") } else { (super::icons::COPY, "Copy") };
    if super::style::icon_button(ui, icon, hint, false).clicked() {
        ui.ctx().copy_text(text());
        let now = ui.input(|i| i.time);
        ui.data_mut(|d| d.insert_temp(id.with("copied"), now));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
    }
}

/// A block of code on a card: its language and a Copy button on a bar above it, its text coloured by kind of word for
/// the languages egui knows (Rust, Python, JavaScript and TypeScript, shell, JSON, TOML, YAML, SQL, C and C++).
fn code_block(ui: &mut egui::Ui, language: &str, code: &str) {
    let t = super::style::theme(ui);
    let radius = super::style::radius(ui);
    // Flat: a quiet surface, no bar; its language and Copy in the top right corner, Copy under the pointer only.
    let shown = egui::Frame::new()
        .fill(t.wash(0.045))
        .corner_radius(radius)
        .inner_margin(egui::Margin { left: 12, right: 48, top: 10, bottom: 10 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = super::style::code(ui, code, language);
            job.wrap.max_width = ui.available_width();
            super::search::mark(ui, &mut job);
            ui.add(egui::Label::new(job).selectable(true));
        });
    let block = shown.response.rect;
    let id = egui::Id::NULL.with(("copied", code));
    let hovered = ui.rect_contains_pointer(block);
    // Level with the first line of the code.
    let line = block.top() + 10.0 + ui.text_style_height(&egui::TextStyle::Monospace) / 2.0;
    let corner = egui::Rect::from_min_max(egui::pos2(block.right() - 120.0, line - 14.0), egui::pos2(block.right() - 4.0, line + 14.0));
    // Drawn over the block, out of the page's flow: what comes next goes under the block, not under this corner.
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::right_to_left(egui::Align::Center)));
    ui.spacing_mut().item_spacing.x = 2.0;
    if hovered || just_copied(ui, id) {
        copy_button(ui, id, || code.to_owned());
    } else if !language.is_empty() {
        // As far from its edge as the code is from the other, and where Copy's icon shows.
        ui.add_space(8.0);
        ui.label(RichText::new(language).small().color(t.dim));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_gives_the_first_line_written_after_it() {
        assert_eq!(split_line("src/main.rs"), ("src/main.rs", None));
        assert_eq!(split_line("src/main.rs:12"), ("src/main.rs", Some(12)));
        assert_eq!(split_line("src/main.rs:12:4"), ("src/main.rs", Some(12)));
        assert_eq!(split_line("src/main.rs:12-20"), ("src/main.rs", Some(12)));
        assert_eq!(split_line("C:/blog/main.rs:12"), ("C:/blog/main.rs", Some(12)));
        assert_eq!(split_line("std::fs"), ("std::fs", None));
    }

    #[test]
    fn the_files_an_answer_names_are_looked_for_again_one_a_frame() {
        let folder = std::env::temp_dir().join(format!("pier-named-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let names: Vec<String> = (0..5).map(|n| format!("{n}.txt")).collect();
        names.iter().for_each(|n| std::fs::write(folder.join(n), "").unwrap());
        let (ctx, root) = (egui::Context::default(), folder.clone());
        let found = |time: f64| {
            let mut found = 0;
            let input = egui::RawInput { time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                set_root(ui.ctx(), Some(root.clone()));
                found = names.iter().filter(|n| file_named(ui, n).is_some()).count();
            });
            out.textures_delta.clear(); // no window here
            found
        };
        assert_eq!(found(1.0), 5, "never seen: at once");
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found(1.0 + RECHECK / 2.0), 5);
        let later: Vec<usize> = (0..5).map(|n| found(1.0 + 2.0 * RECHECK + f64::from(n) / 240.0)).collect();
        assert_eq!(later, [4, 3, 2, 1, 0]);
    }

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

    #[test]
    fn a_br_is_a_line_break_except_in_code() {
        let read = |text: &str| match &blocks(text)[0] {
            Block::Table(rows) => plain(&rows[1][0]),
            Block::Paragraph(spans) => plain(spans),
            other => panic!("{other:?}"),
        };
        assert_eq!(read("| A |\n|---|\n| one<br>two<BR />`<br>` |"), "one\u{2060}\ntwo\u{2060}\n<br>");
        assert_eq!(read("one<br/>two <b>"), "one\ntwo <b>");
        assert!(bare(&blocks("one\n\n<br>\n\ntwo")[1]), "alone on its line: nothing to show");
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
    fn an_answer_being_written_never_shows_its_marks() {
        let shown = |text: &str| settled(text).into_owned();
        assert_eq!(shown("Hello **wor"), "Hello **wor**");
        assert_eq!(shown("Hello **wor "), "Hello **wor**");
        assert_eq!(shown("Hello **wor*"), "Hello **wor**");
        assert_eq!(shown("Hello **"), "Hello ");
        assert_eq!(shown("Hello *"), "Hello");
        assert_eq!(shown("**Hello** wor"), "**Hello** wor");
        assert_eq!(shown("- run `cargo"), "- run `cargo`");
        assert_eq!(shown("**run `cargo"), "**run `cargo`**");
        assert_eq!(shown("**run `"), "**run**");
        assert_eq!(shown("`2 ** 3` is 8, 2 \\** 3"), "`2 ** 3` is 8, 2 \\** 3");
        assert_eq!(shown("See [the no"), "See the no");
        assert_eq!(shown("See [the notes]"), "See the notes");
        assert_eq!(shown("See [the notes](https://a**b_[c"), "See the notes");
        assert_eq!(shown("See **[`feed.rs`](src/fe"), "See **`feed.rs`**");
        assert_eq!(shown("See [**the no"), "See **the no**");
        assert_eq!(shown("See [the notes](a.md) and"), "See [the notes](a.md) and");
        assert_eq!(shown("Left:\n- [ "), "Left:\n", "not a title over a line");
        assert_eq!(shown("Left:\n- [ ] run"), "Left:\n- [ ] run");
        assert_eq!(shown("From [0, 1) and"), "From [0, 1) and");
        assert_eq!(shown("See [the f() func"), "See the f() func");
        assert_eq!(shown("See [1] and `a[0` or b[0"), "See [1] and `a[0` or b[0");
        // A title for an instant.
        assert_eq!(shown("The files are:\n-"), "The files are:\n");
        assert_eq!(shown("The files are:\n- **"), "The files are:\n");
        assert_eq!(shown("The files are:\n- a"), "The files are:\n- a");
        // A table shows with its header's line, then row by row.
        for text in ["Here:\n\n| Fi", "Here:\n\n| File |\n", "Here:\n\n| File |\n|--"] {
            assert_eq!(shown(text), "Here:\n\n");
        }
        assert_eq!(shown("| File |\n|---|\n| a"), "| File |\n|---|\n| a");
        // Code is written as it is.
        assert_eq!(shown("```\n| a **b\n-"), "```\n| a **b\n-");
        // An answer, letter by letter.
        let answer = "The **files** are:\n\n- run `cargo test`, **then `x` too**\n- **é** and `ça`\n- see [**the** notes](https://a.b/c), [`x`](x.rs)\n\n| File | State |\n|---|---|\n| a | **ok** |\n| `b` | no |\n\n## Next\n\n1. **All** of it\n";
        for (end, _) in answer.char_indices() {
            let text: String = blocks(&settled(&answer[..end])).iter().map(words).collect();
            assert!(!text.contains(['*', '`', '|', '#', '[', ']', '/']), "{text:?} after {:?}", &answer[..end]);
        }
    }

    /// The words of a block, as they are read.
    fn words(block: &Block) -> String {
        match block {
            Block::Heading(_, spans) | Block::Paragraph(spans) | Block::Quote(spans) | Block::Item(_, _, spans) => plain(spans),
            Block::Table(rows) => rows.iter().flatten().map(|cell| plain(cell)).collect(),
            Block::Code(_, code) => code.clone(),
            Block::Rule => "---".into(),
        }
    }

    #[test]
    fn a_link_keeps_its_address_and_a_written_address_is_a_link() {
        let links = |text: &str| -> Vec<(String, String)> {
            let blocks = blocks(text);
            let Block::Paragraph(spans) = &blocks[0] else { panic!("{blocks:?}") };
            spans.iter().flat_map(linked).filter_map(|s| s.link.map(|l| (s.text, l))).collect()
        };
        let one = |text: &str, address: &str| vec![(text.to_owned(), address.to_owned())];
        assert_eq!(links("[Open the app](http://localhost:5173/a)"), one("Open the app", "http://localhost:5173/a"));
        for (said, address) in [
            ("Open http://localhost:5173.", "http://localhost:5173"),
            ("(see https://a.dev/x_y_z)", "https://a.dev/x_y_z"),
            ("Ready: [http://localhost:5173].", "http://localhost:5173"),
            ("Open http://[::1]:5173/ now", "http://[::1]:5173/"),
            ("https://a.dev/Rust_(language), then", "https://a.dev/Rust_(language)"),
            ("**http://localhost:5173**", "http://localhost:5173"),
            ("Open `http://localhost:5173`", "http://localhost:5173"),
            ("<https://a.dev>", "https://a.dev"),
        ] {
            assert_eq!(links(said), one(address, address), "{said}");
        }
        for none in ["`curl http://localhost:5173`", "http is not https://", "xhttpd"] {
            assert!(links(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn the_settings_on_top_of_a_file_are_not_a_title() {
        for text in ["---\ntitle: Tea\naccent: \"#0066cc\"\n---\n\n## One\n", "\u{feff}---\r\ntitle: Tea\r\n---\r\n## One"] {
            assert!(matches!(&blocks_of_file(text)[..], [Block::Heading(2, words)] if words[0].text == "One"), "{text}");
        }
        // Alone, they are what there is to read; a line across is no setting.
        assert!(matches!(&blocks_of_file("---\nname: tea\n---\n")[..], [Block::Code(_, code)] if code.contains("name: tea")));
        assert_eq!(blocks_of_file("---\n\nWords\n\n---\n"), blocks("---\n\nWords\n\n---\n"));
    }

    #[test]
    fn ordered_lists_count_from_their_start() {
        let b = blocks("3. a\n4. b");
        assert!(matches!(&b[..], [Block::Item(1, m1, _), Block::Item(1, m2, _)] if m1 == "3." && m2 == "4."));
    }

    #[test]
    fn an_html_block_does_not_run_into_the_title_after_it() {
        let blocks = super::blocks("<details>\nsome words\n</details>\n\n## Title\n");
        assert_eq!(blocks.len(), 2);
        assert!(matches!(&blocks[1], super::Block::Heading(2, words) if words[0].text == "Title"));
    }

    #[test]
    fn what_follows_a_block_of_code_goes_under_it() {
        use egui_kittest::kittest::Queryable as _;
        let code = "one\ntwo\nthree\nfour\nfive";
        let h = egui_kittest::Harness::new_ui(move |ui| show(ui, &mut Doc::default(), &format!("```rust\n{code}\n```\n\nAfter")));
        let (code, after) = (h.get_by_label(code).rect(), h.get_by_label("After").rect());
        assert!(after.top() > code.bottom(), "{after:?} under {code:?}");
    }
    #[test]
    fn a_long_file_draws_only_what_is_in_sight_even_under_a_menu() {
        use egui_kittest::kittest::Queryable as _;
        let text: String = (0..500).map(|n| format!("Line {n}\n\n")).collect();
        let mut doc = Doc::default();
        let mut h = egui_kittest::Harness::builder().with_size([400.0, 300.0]).build_ui(move |ui| {
            let far = egui::ScrollArea::vertical().vertical_scroll_offset(5000.0);
            far.show(ui, |ui| show_doc(ui, &mut doc, &text, 0));
        });
        h.run_steps(3);
        egui::Popup::open_id(&h.ctx, egui::Id::NULL.with("a menu"));
        h.step();
        assert!(egui::Popup::is_any_open(&h.ctx));
        let drawn = h.query_all_by_label_contains("Line ").count();
        assert!((5..40).contains(&drawn), "{drawn}");
    }

    #[test]
    fn a_table_is_selected_with_the_words_around_it_and_copied_as_rows() {
        let text = "Before\n\n| File | Branch |\n|---|---|\n| `a.txt`<br>new | pier/one |\n| b.txt | |\n\nAfter `it` all";
        let mut h = egui_kittest::Harness::builder().with_size([500.0, 300.0]).build_ui(move |ui| {
            if !super::super::style::fonts_ready(ui) {
                ui.ctx().add_plugin(CleanCopy);
                return;
            }
            show(ui, &mut Doc::default(), text)
        });
        use egui_kittest::kittest::Queryable as _;
        let (from, to) = (h.get_by_label("Before").rect(), h.get_by_label_contains("After").rect());
        h.drag_at(from.left_center() + egui::vec2(1.0, 0.0));
        h.run();
        for y in [40.0, 70.0, 100.0] {
            h.hover_at(egui::pos2(from.left() + 20.0, y));
            h.run();
        }
        h.hover_at(to.right_center() - egui::vec2(1.0, 0.0));
        h.run();
        h.drop_at(to.right_center() - egui::vec2(1.0, 0.0));
        h.run();
        h.event(egui::Event::Copy);
        h.step();
        let said = h.output().platform_output.commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        });
        assert_eq!(said.as_deref(), Some("Before\n\nFile\tBranch\na.txt new\tpier/one\nb.txt\t\n\nAfter it all"));
    }
}
