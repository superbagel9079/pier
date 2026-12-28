//! Word files: read as Markdown and pictures, made from Markdown.

use super::source::{self, Block, Look, Run, Words, escape};
use super::zip::{Zip, pack};
use roxmltree::Node;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) fn is(node: &Node, name: &str) -> bool {
    node.tag_name().name() == name
}

pub(super) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| is(n, name))
}

/// The attribute `name`, whatever its namespace.
pub(super) fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// `<name w:val="…"/>` in `node`.
pub(super) fn val<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name).and_then(|n| attr(n, "val"))
}

struct Reader {
    links: HashMap<String, (String, String)>,
    /// The level of each heading style; 0 for the title's.
    headings: HashMap<String, u8>,
    /// The list each style is in.
    lists: HashMap<String, String>,
    /// The first number of each level of a list; none for points.
    numbered: HashMap<(String, u8), Option<u64>>,
    /// The number each is at.
    at: HashMap<(String, u8), u64>,
    /// The room the sign of each level takes: what is below it goes in by as much.
    signs: [usize; 9],
    /// The letters notes may still take: a crafted file names one long note many times.
    room: std::cell::Cell<usize>,
    /// The styles of code and of quotations.
    code: HashSet<String>,
    quotes: HashSet<String>,
    /// The words of each note, by its kind and its number.
    notes: HashMap<(&'static str, String), String>,
    /// Its last line was code.
    in_code: bool,
    /// The list its last line was in.
    list: String,
    out: String,
}

/// The document's text, as Markdown.
pub fn read(zip: &Zip) -> Result<String, String> {
    let main = zip.links("").into_values().find(|(kind, _)| kind == "officeDocument").map_or("word/document.xml".into(), |(_, to)| to);
    let text = zip.text(&main).ok_or("This is not a Word file.")?;
    let xml = super::xml(&text)?;
    let links = zip.links(&main);
    let part = |kind: &str| links.values().find(|(k, _)| k == kind).and_then(|(_, to)| zip.text(to));
    let (mut headings, mut lists, mut numbered) = (HashMap::new(), HashMap::new(), HashMap::new());
    let (mut code, mut quotes) = (HashSet::new(), HashSet::new());
    if let Some(text) = part("styles")
        && let Ok(xml) = super::xml(&text)
    {
        for style in xml.root_element().children().filter(|n| is(n, "style")) {
            let Some(id) = attr(style, "styleId") else { continue };
            // The name is the same in every language, the id is not.
            let name = val(style, "name").unwrap_or_default().to_lowercase();
            let level = name.strip_prefix("heading ").and_then(|n| n.parse::<u8>().ok()).or((name == "title").then_some(0));
            headings.extend(level.map(|l| (id.to_owned(), l)));
            if name.ends_with("quote") {
                quotes.insert(id.to_owned());
            }
            if child(style, "rPr").is_some_and(is_code) {
                code.insert(id.to_owned());
            }
            let list = child(style, "pPr").and_then(|p| child(p, "numPr")).and_then(|n| val(n, "numId"));
            lists.extend(list.map(|l| (id.to_owned(), l.to_owned())));
        }
    }
    if let Some(text) = part("numbering")
        && let Ok(xml) = super::xml(&text)
    {
        let mut kinds: HashMap<&str, Vec<(u8, Option<u64>)>> = HashMap::new();
        for node in xml.root_element().children() {
            if is(&node, "abstractNum") {
                let start = |l: Node| val(l, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
                let level = |l: Node| {
                    let level = attr(l, "ilvl")?.parse().ok().filter(|l| *l < 9)?;
                    Some((level, (!matches!(val(l, "numFmt"), Some("bullet" | "none"))).then(|| start(l))))
                };
                // Nine levels are all Word has.
                kinds.insert(attr(node, "abstractNumId").unwrap_or_default(), node.children().filter_map(level).take(9).collect());
            } else if is(&node, "num")
                && let (Some(id), Some(levels)) = (attr(node, "numId"), val(node, "abstractNumId").and_then(|a| kinds.get(a)))
            {
                numbered.extend(levels.iter().map(|(level, n)| ((id.to_owned(), *level), *n)));
            }
        }
    }
    let mut notes = HashMap::new();
    for (kind, name) in [("footnotes", "footnote"), ("endnotes", "endnote")] {
        let Some(text) = part(kind) else { continue };
        let Ok(xml) = super::xml(&text) else { continue };
        for note in xml.root_element().children().filter(|n| is(n, name) && attr(*n, "type").is_none()) {
            let words: String = note.descendants().filter(|n| is(n, "t")).filter_map(|n| n.text()).collect();
            notes.extend(attr(note, "id").map(|id| ((name, id.to_owned()), words.trim().to_owned())));
        }
    }
    let mut reader = Reader {
        links,
        headings,
        lists,
        numbered,
        code,
        quotes,
        notes,
        at: HashMap::new(),
        signs: [3; 9],
        room: (20 << 20).into(),
        in_code: false,
        list: String::new(),
        out: String::new(),
    };
    let body = child(xml.root_element(), "body").ok_or("This is not a Word file.")?;
    reader.blocks(body);
    Ok(reader.out)
}

/// A letter of a font of signs: the usual ones, a box for the others, so that one is seen to be there.
pub(super) fn symbol(node: Node) -> char {
    let code = attr(node, "char").and_then(|c| u32::from_str_radix(c, 16).ok()).unwrap_or(0);
    let font = attr(node, "font").unwrap_or_default().to_lowercase();
    if !(0xF000..0xF100).contains(&code) && !font.contains("symbol") && !font.contains("dings") {
        return char::from_u32(code).filter(|c| !c.is_control()).unwrap_or('□');
    }
    sign(code, &font)
}

/// The letter `code` of a `font` of signs, a common letter instead.
pub(super) fn sign(code: u32, font: &str) -> char {
    let signs: &[(u32, char)] = if font.contains("dings") {
        &[
            (0xFC, '✓'),
            (0xFE, '☑'),
            (0xFD, '☒'),
            (0x52, '☑'),
            (0x54, '☒'),
            (0xFB, '✗'),
            (0xA8, '☐'),
            (0x6F, '☐'),
            (0xE0, '→'),
            (0xDF, '←'),
            (0xA7, '▪'),
            (0x6C, '●'),
            (0x6E, '■'),
            (0xD8, '➢'),
            (0x76, '❖'),
            (0x71, '❑'),
        ]
    } else {
        &[
            (0xB1, '±'),
            (0xA3, '≤'),
            (0xB3, '≥'),
            (0xB4, '×'),
            (0xB8, '÷'),
            (0xB9, '≠'),
            (0xBB, '≈'),
            (0xAE, '→'),
            (0xAC, '←'),
            (0xAB, '↔'),
            (0xDE, '⇒'),
            (0xA5, '∞'),
            (0xB0, '°'),
            (0xB7, '•'),
            (0x61, 'α'),
            (0x62, 'β'),
            (0x67, 'γ'),
            (0x64, 'δ'),
            (0x44, 'Δ'),
            (0x6C, 'λ'),
            (0x6D, 'μ'),
            (0x70, 'π'),
            (0x73, 'σ'),
            (0x53, 'Σ'),
            (0x77, 'ω'),
            (0x57, 'Ω'),
            (0x71, 'θ'),
            (0xD6, '√'),
            (0xE5, '∑'),
            (0xF2, '∫'),
            (0xCE, '∈'),
        ]
    };
    signs.iter().find(|(c, _)| *c == code & 0xFF).map_or('□', |(_, sign)| *sign)
}

/// Letters all of one width.
fn is_code(props: Node) -> bool {
    let font = child(props, "rFonts").and_then(|f| attr(f, "ascii")).unwrap_or_default().to_lowercase();
    ["consolas", "courier", "mono", "cascadia"].iter().any(|name| font.contains(name))
}

impl Reader {
    fn blocks(&mut self, at: Node) {
        for node in at.children() {
            match node.tag_name().name() {
                "p" => self.paragraph(node),
                "tbl" => self.table(node),
                "sdt" | "sdtContent" | "ins" | "customXml" | "smartTag" => self.blocks(node),
                _ => {}
            }
        }
    }

    /// Adds a block of its own; `tight`: right under the last one (a list's lines).
    fn push(&mut self, text: &str, tight: bool) {
        if !self.out.is_empty() {
            self.out.push_str(if tight { "\n" } else { "\n\n" });
        }
        self.out.push_str(text);
    }

    fn paragraph(&mut self, p: Node) {
        let mut pictures = vec![];
        let text = self.words(p, &mut pictures);
        let text = text.trim();
        let props = child(p, "pPr");
        let style = props.and_then(|n| val(n, "pStyle")).unwrap_or_default();
        let own = props.and_then(|n| child(n, "numPr"));
        let list =
            own.and_then(|n| val(n, "numId")).or(self.lists.get(style).map(String::as_str)).filter(|id| *id != "0").map(str::to_owned);
        let mut runs = vec![];
        let code = self.code.contains(style) && !self.headings.contains_key(style) && {
            self.runs(p, &Run::default(), &mut runs, &mut vec![]);
            !runs.iter().any(|r| r.text.contains("```"))
        };
        let was_code = std::mem::replace(&mut self.in_code, code);
        if code {
            // The paragraphs one after the other are one block.
            let lines: String = runs.iter().map(|r| r.text.as_str()).collect();
            if was_code && self.out.ends_with("\n```") {
                self.out.truncate(self.out.len() - 4);
            } else {
                self.push("```", false);
            }
            self.push(&format!("{lines}\n```"), true);
            return;
        }
        let level: u8 = own.and_then(|n| val(n, "ilvl")).and_then(|l| l.parse().ok()).unwrap_or(0).min(8);
        if !text.is_empty() {
            if let Some(level) = self.headings.get(style) {
                let line = format!("{} {}", "#".repeat((*level).clamp(1, 6) as usize), text.replace('\n', " "));
                self.push(&line, false);
            } else if let Some(list) = list {
                let sign = match self.numbered.get(&(list.clone(), level)).copied().flatten() {
                    Some(start) => {
                        let n = self.at.get(&(list.clone(), level)).map_or(start, |n| n.saturating_add(1));
                        self.at.insert((list.clone(), level), n);
                        format!("{n}.")
                    }
                    None => "-".into(),
                };
                // Those below it start again.
                self.at.retain(|(of, l), _| *of != list || *l <= level);
                self.signs[level as usize] = (sign.len() + 1).max(3);
                let indent = self.signs[..level as usize].iter().sum();
                let line = format!("{}{sign} {}", " ".repeat(indent), text.replace('\n', " "));
                let last = |t: &str| {
                    let line = t.rsplit('\n').next().unwrap_or_default().trim_start();
                    line.starts_with("- ")
                        || line.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(". ") && !line.starts_with('.')
                };
                let tight = (level > 0 || list == self.list) && last(&self.out);
                if level == 0 {
                    self.list.clone_from(&list);
                }
                self.push(&line, tight);
            } else if self.quotes.contains(style) {
                self.push(&format!("> {}", text.replace('\n', "\n> ")), false);
            } else {
                self.push(text, false);
            }
        }
        self.pictures(pictures);
    }

    fn pictures(&mut self, pictures: Vec<String>) {
        for _ in pictures {
            self.push("[picture]", false);
        }
    }

    /// The letters of a paragraph, with their look; the pictures in it go to `pictures`.
    fn words(&self, at: Node, pictures: &mut Vec<String>) -> String {
        // Runs of one look together: Word cuts a word in many.
        let mut runs: Words = vec![];
        self.runs(at, &Run::default(), &mut runs, pictures);
        let mut out = String::new();
        for run in runs {
            if run.code && run.link.is_none() && !run.text.trim().is_empty() && !run.text.contains(['`', '\n']) {
                let inner = run.text.trim();
                let (start, end) = run.text.split_once(inner).unwrap_or_default();
                out.push_str(&format!("{start}`{inner}`{end}"));
                continue;
            }
            let text = &run.text;
            let inner = text.trim();
            if inner.is_empty() {
                out.push_str(text);
                continue;
            }
            let start = &text[..text.len() - text.trim_start().len()];
            let end = &text[text.trim_end().len()..];
            let sign = match (run.bold, run.italic) {
                (true, true) => "***",
                (true, false) => "**",
                (false, true) => "*",
                _ => "",
            };
            let strike = if run.strike { "~~" } else { "" };
            let text = format!("{strike}{sign}{inner}{sign}{strike}");
            out.push_str(start);
            match &run.link {
                Some(link) if link != inner => out.push_str(&format!("[{text}]({})", link.replace(' ', "%20").replace(')', "%29"))),
                _ => out.push_str(&text),
            }
            out.push_str(end);
        }
        out
    }

    fn runs(&self, at: Node, style: &Run, out: &mut Words, pictures: &mut Vec<String>) {
        for node in at.children() {
            match node.tag_name().name() {
                "r" => {
                    let props = child(node, "rPr");
                    let on =
                        |name: &str| props.and_then(|p| child(p, name)).is_some_and(|n| !matches!(attr(n, "val"), Some("0" | "false")));
                    if on("vanish") {
                        continue;
                    }
                    let code = props.is_some_and(|p| is_code(p) || val(p, "rStyle").is_some_and(|s| self.code.contains(s)));
                    let run = Run { bold: on("b"), italic: on("i"), strike: on("strike"), code, ..style.clone() };
                    self.runs(node, &run, out, pictures);
                }
                "t" => add(out, style, node.text().unwrap_or_default()),
                "tab" => add(out, style, " "),
                "noBreakHyphen" => add(out, style, "-"),
                "br" | "cr" => add(out, style, "\n"),
                "sym" => add(out, style, symbol(node).encode_utf8(&mut [0; 4])),
                // In an equation: `a/(b+c)`, `x^2`, `x_1`.
                "num" | "den" | "sup" | "sub" => {
                    let mut inner = vec![];
                    self.runs(node, style, &mut inner, pictures);
                    let words = source::plain(&inner);
                    add(
                        out,
                        style,
                        match node.tag_name().name() {
                            "den" => "/",
                            "sup" if !words.is_empty() => "^",
                            "sub" if !words.is_empty() => "_",
                            _ => "",
                        },
                    );
                    add(out, style, &if words.chars().count() > 1 { format!("({words})") } else { words });
                }
                "footnoteReference" | "endnoteReference" => {
                    let kind = if is(&node, "footnoteReference") { "footnote" } else { "endnote" };
                    let note = attr(node, "id").and_then(|id| self.notes.get(&(kind, id.to_owned()))).filter(|n| !n.is_empty());
                    if let Some((note, left)) = note.and_then(|n| Some((n, self.room.get().checked_sub(n.len())?))) {
                        self.room.set(left);
                        add(out, style, &format!(" (note: {note})"));
                    }
                }
                "hyperlink" => {
                    let link = attr(node, "id").and_then(|id| self.links.get(id)).map(|(_, to)| to.clone());
                    self.runs(node, &Run { link, ..style.clone() }, out, pictures);
                }
                // The same thing again, for an older Word.
                "Fallback" => {}
                "blip" => pictures.extend(attr(node, "embed").and_then(|id| self.links.get(id)).map(|(_, to)| to.clone())),
                // A text box: its lines, in the paragraph it hangs on.
                "txbxContent" => {
                    for p in node.children() {
                        self.runs(p, style, out, pictures);
                        add(out, style, "\n");
                    }
                }
                "instrText" | "pPr" | "rPr" | "delText" | "del" | "moveFrom" => {}
                _ => self.runs(node, style, out, pictures),
            }
        }
    }

    fn table(&mut self, table: Node) {
        let mut rows: Vec<Vec<String>> = vec![];
        let mut pictures = vec![];
        // Those in a repeated section too, not those of a table in a cell.
        for row in table.descendants().filter(|n| is(n, "tr") && n.ancestors().skip(1).find(|a| is(a, "tbl")) == Some(table)) {
            let mut cells = vec![];
            for cell in row.descendants().filter(|n| is(n, "tc") && n.ancestors().find(|a| is(a, "tr")) == Some(row)) {
                let mut lines = vec![];
                // The lines of a text box come with the paragraph it hangs on.
                let own = |p: &Node| !p.ancestors().take_while(|a| *a != cell).any(|a| is(&a, "txbxContent") || is(&a, "Fallback"));
                for p in cell.descendants().filter(|n| is(n, "p") && own(n)) {
                    let line = self.words(p, &mut pictures);
                    // A head is drawn bold already.
                    let line = if rows.is_empty() { line.replace("**", "") } else { line };
                    lines.extend((!line.trim().is_empty()).then(|| line.trim().replace('\n', " ")));
                }
                let props = child(cell, "tcPr");
                // The rest of a cell over several rows.
                let below = props.and_then(|p| child(p, "vMerge")).is_some_and(|m| attr(m, "val") != Some("restart"));
                cells.push(if below { String::new() } else { lines.join(" ") });
                let wide: usize = props.and_then(|p| val(p, "gridSpan")).and_then(|n| n.parse().ok()).unwrap_or(1);
                cells.extend((1..wide.min(64)).map(|_| String::new()));
            }
            rows.push(cells);
        }
        let text = markdown_table(&rows);
        if !text.is_empty() {
            self.push(&text, false);
        }
        self.pictures(pictures);
    }
}

/// `rows` as a Markdown table, the first one its head.
pub fn markdown_table(rows: &[Vec<String>]) -> String {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        out.push('|');
        // The head as wide as the widest: Markdown wants it. The others only what they have.
        for c in 0..if i == 0 { width } else { row.len() } {
            out.push_str(&row.get(c).map(|t| t.replace('|', "\\|").replace('\n', " ")).unwrap_or_default());
            out.push('|');
        }
        if i == 0 {
            out.push_str(&format!("\n|{}", "-|".repeat(width)));
        }
        if i + 1 < rows.len() {
            out.push('\n');
        }
    }
    out
}

fn add(out: &mut Words, style: &Run, text: &str) {
    match out.last_mut() {
        Some(last) if Run { text: String::new(), ..last.clone() } == Run { text: String::new(), ..style.clone() } => {
            last.text.push_str(text)
        }
        _ => out.push(Run { text: text.to_owned(), ..style.clone() }),
    }
}

// ------------------------------------------------------------------------------------------------------------- making

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
pub(super) const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What a document holds besides its text.
#[derive(Default)]
struct Extra {
    links: Vec<(&'static str, String)>,
    pictures: Vec<(String, Vec<u8>)>,
    lists: Vec<(usize, u64)>,
}

impl Extra {
    /// The id of a link to `to`, made if need be.
    fn link(&mut self, kind: &'static str, to: &str) -> usize {
        let at = self.links.iter().position(|(k, t)| *k == kind && t == to).unwrap_or_else(|| {
            self.links.push((kind, to.to_owned()));
            self.links.len() - 1
        });
        at + 10
    }
}

/// The document made of `blocks`; what could not go in is said in `left`.
pub fn make(look: &Look, blocks: &[Block], base: &Path, left: &mut Vec<String>) -> Vec<u8> {
    let mut extra = Extra::default();
    let mut body = String::new();
    // In twentieths of a point: the page, its margins of 2.2 cm.
    let (w, h) = if look.letter { (12240, 15840) } else { (11906, 16838) };
    let (w, h) = if look.landscape { (h, w) } else { (w, h) };
    let room = w - 2 * 1247;
    if !look.title.is_empty() {
        body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr>{}</w:p>"#, letters(&look.title, "")));
        if !look.subtitle.is_empty() {
            body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Subtitle"/></w:pPr>{}</w:p>"#, letters(&look.subtitle, "")));
        }
    }
    for block in blocks {
        match block {
            Block::Heading(level, words) => {
                body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Heading{level}"/></w:pPr>{}</w:p>"#, runs(words, &mut extra)));
            }
            Block::Paragraph(words) => body.push_str(&format!("<w:p>{}</w:p>", runs(words, &mut extra))),
            Block::Quote(words) => {
                body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr>{}</w:p>"#, runs(words, &mut extra)));
            }
            Block::Item { depth, list, number, words } => {
                let id = match number {
                    None => 1,
                    Some(n) => {
                        let at = extra.lists.iter().position(|(l, _)| l == list).unwrap_or_else(|| {
                            extra.lists.push((*list, *n));
                            extra.lists.len() - 1
                        });
                        at + 2
                    }
                };
                body.push_str(&format!(
                    r#"<w:p><w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="{depth}"/><w:numId w:val="{id}"/></w:numPr></w:pPr>{}</w:p>"#,
                    runs(words, &mut extra)
                ));
            }
            Block::Table(rows) => {
                if rows.iter().any(|r| r.len() > COLUMNS) {
                    left.push(format!("a table has more than {COLUMNS} columns, the most Word takes: the others are left out"));
                }
                table(&mut body, rows, look, room, &mut extra);
            }
            Block::Code { text, .. } => {
                body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Code"/></w:pPr>{}</w:p>"#, letters(text, "")));
            }
            Block::Picture { path, alt } => match source::picture(path, base) {
                Ok(p) => {
                    let n = extra.pictures.len() + 1;
                    let name = format!("image{n}.{}", p.ext);
                    let id = extra.link("image", &format!("media/{name}"));
                    // In EMU: as big as it is at 96 dots an inch, no wider than the text nor taller than most of the page.
                    let (pw, ph) = (f64::from(p.width) * 9525.0, f64::from(p.height) * 9525.0);
                    let k = (f64::from(room) * 635.0 / pw).min(f64::from(h) * 635.0 * 0.7 / ph).min(1.0);
                    let (cx, cy) = ((pw * k) as u64, (ph * k) as u64);
                    let alt = escape(alt);
                    body.push_str(&format!(
                        r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:drawing><wp:inline><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{n}" name="Picture {n}" descr="{alt}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
                    ));
                    if !alt.is_empty() {
                        body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="Caption"/></w:pPr><w:r><w:t>{alt}</w:t></w:r></w:p>"#));
                    }
                    extra.pictures.push((name, p.bytes));
                }
                Err(why) => left.push(why),
            },
            Block::Rule => body
                .push_str(r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="C8CDD3"/></w:pBdr></w:pPr></w:p>"#),
            Block::PageBreak => body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#),
        }
    }
    let turned = if look.landscape { r#" w:orient="landscape""# } else { "" };
    let document = format!(
        r#"{XML}<w:document {NS}><w:body>{body}<w:sectPr><w:footerReference w:type="default" r:id="rId3"/><w:pgSz w:w="{w}" w:h="{h}"{turned}/><w:pgMar w:top="1247" w:right="1247" w:bottom="1247" w:left="1247" w:header="680" w:footer="567" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut rels = String::new();
    for (i, (kind, to)) in extra.links.iter().enumerate() {
        let mode = if *kind == "hyperlink" { r#" TargetMode="External""# } else { "" };
        rels.push_str(&format!(r#"<Relationship Id="rId{}" Type="{REL}/{kind}" Target="{}"{mode}/>"#, i + 10, escape(to)));
    }
    let mut files = vec![
        ("[Content_Types].xml".to_owned(), format!(r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#).into_bytes()),
        ("_rels/.rels".into(), format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#).into_bytes()),
        ("docProps/core.xml".into(), core(&look.title).into_bytes()),
        ("word/document.xml".into(), document.into_bytes()),
        ("word/_rels/document.xml.rels".into(), format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{REL}/numbering" Target="numbering.xml"/><Relationship Id="rId3" Type="{REL}/footer" Target="footer1.xml"/>{rels}</Relationships>"#).into_bytes()),
        ("word/styles.xml".into(), styles(look).into_bytes()),
        ("word/numbering.xml".into(), numbering(&extra.lists).into_bytes()),
        ("word/footer1.xml".into(), format!(r#"{XML}<w:ftr {NS}><w:p><w:pPr><w:pStyle w:val="Footer"/></w:pPr><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#).into_bytes()),
    ];
    files.extend(extra.pictures.into_iter().map(|(name, bytes)| (format!("word/media/{name}"), bytes)));
    pack(&files)
}

/// The document's own card: its title.
pub(super) fn core(title: &str) -> String {
    format!(
        r#"{XML}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        escape(title)
    )
}

/// `text` as a run of properties `props`, its lines kept.
fn letters(text: &str, props: &str) -> String {
    let mut out = String::from("<w:r>");
    if !props.is_empty() {
        out.push_str(&format!("<w:rPr>{props}</w:rPr>"));
    }
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<w:br/>");
        }
        out.push_str(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(line)));
    }
    out.push_str("</w:r>");
    out
}

fn runs(words: &[Run], extra: &mut Extra) -> String {
    let mut out = String::new();
    for run in words {
        let web = run.link.as_deref().filter(|l| ["http://", "https://", "mailto:"].iter().any(|s| l.starts_with(s)));
        // In the order Word's own rules want.
        let mut props = String::new();
        let signs = [
            (web.is_some(), r#"<w:rStyle w:val="Hyperlink"/>"#),
            (run.code && web.is_none(), r#"<w:rStyle w:val="CodeLetters"/>"#),
            (run.bold, "<w:b/>"),
            (run.italic, "<w:i/>"),
            (run.strike, "<w:strike/>"),
        ];
        signs.iter().filter(|(on, _)| *on).for_each(|(_, sign)| props.push_str(sign));
        let run = letters(&run.text, &props);
        match web {
            Some(link) => out.push_str(&format!(r#"<w:hyperlink r:id="rId{}">{run}</w:hyperlink>"#, extra.link("hyperlink", link))),
            None => out.push_str(&run),
        }
    }
    out
}

/// Whether each column of `rows` (its head aside) holds numbers: it is then lined up at the right.
pub(super) fn numbers(rows: &[Vec<Words>]) -> Vec<bool> {
    let number = |t: &str| t.chars().any(|c| c.is_ascii_digit()) && !t.chars().any(char::is_alphabetic);
    let is = |c: usize| {
        let mut cells = rows.iter().skip(1).filter_map(|r| r.get(c)).map(|w| source::plain(w)).filter(|t| !t.trim().is_empty()).peekable();
        cells.peek().is_some() && cells.all(|t| number(&t))
    };
    (0..rows.iter().map(Vec::len).max().unwrap_or(0)).map(is).collect()
}

/// A table of Word has no more.
const COLUMNS: usize = 63;

fn table(body: &mut String, rows: &[Vec<Words>], look: &Look, room: i32, extra: &mut Extra) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).clamp(1, COLUMNS);
    let numbers = numbers(rows);
    let widths = shares(rows, columns);
    let grid: Vec<i32> = widths.iter().map(|w| (w * f64::from(room)) as i32).collect();
    body.push_str(&format!(
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="Lines"/><w:tblW w:w="5000" w:type="pct"/><w:tblLook w:val="0420" w:firstRow="1" w:noHBand="0"/></w:tblPr><w:tblGrid>{}</w:tblGrid>"#,
        grid.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)).collect::<String>()
    ));
    for (i, row) in rows.iter().enumerate() {
        body.push_str(if i == 0 {
            r#"<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"#
        } else {
            "<w:tr><w:trPr><w:cantSplit/></w:trPr>"
        });
        for (c, width) in grid.iter().enumerate() {
            let words = row.get(c).cloned().unwrap_or_default();
            let words: Words = words.into_iter().map(|w| Run { bold: w.bold || i == 0, ..w }).collect();
            let shade = if i == 0 {
                format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, tint(look.accent(), 0.86))
            } else {
                String::new()
            };
            let side = if numbers.get(c) == Some(&true) { r#"<w:jc w:val="right"/>"# } else { "" };
            body.push_str(&format!(
                r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>{shade}</w:tcPr><w:p><w:pPr><w:pStyle w:val="Cell"/>{side}</w:pPr>{}</w:p></w:tc>"#,
                runs(&words, extra)
            ));
        }
        body.push_str("</w:tr>");
    }
    body.push_str(r#"</w:tbl><w:p><w:pPr><w:pStyle w:val="Cell"/></w:pPr></w:p>"#);
}

/// The part of the width each column of `rows` takes, by its words.
pub(super) fn shares(rows: &[Vec<Words>], columns: usize) -> Vec<f64> {
    let wide =
        |c: usize| rows.iter().filter_map(|r| r.get(c)).map(|w| source::plain(w).chars().count()).max().unwrap_or(0).clamp(6, 45) as f64;
    let widths: Vec<f64> = (0..columns).map(wide).collect();
    let sum: f64 = widths.iter().sum();
    widths.iter().map(|w| w / sum).collect()
}

/// `accent` (six hexadecimal digits), `k` of the way to white.
pub(super) fn tint(accent: &str, k: f64) -> String {
    let part = |i: usize| f64::from(u8::from_str_radix(&accent[i..i + 2], 16).unwrap_or(0));
    [0, 2, 4].map(|i| format!("{:02X}", (part(i) + (255.0 - part(i)) * k).round() as u8)).concat()
}

fn styles(look: &Look) -> String {
    let (font, accent) = (escape(look.font()), look.accent());
    let heading = |n: u8, size: u8, before: u16| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{before}" w:after="80" w:line="240" w:lineRule="auto"/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:color w:val="{accent}"/><w:sz w:val="{size}"/></w:rPr></w:style>"#,
            n - 1
        )
    };
    let paragraph = |id: &str, name: &str, pr: &str, rpr: &str| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr>{pr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"#
        )
    };
    let line = |side: &str| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="C8CDD3"/>"#);
    let all = [
        format!(r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}" w:cs="{font}"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#),
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#.into(),
        heading(1, 34, 360),
        heading(2, 28, 280),
        heading(3, 24, 220),
        heading(4, 22, 180),
        paragraph("Title", "Title", r#"<w:spacing w:before="0" w:after="60" w:line="240" w:lineRule="auto"/>"#, r#"<w:b/><w:sz w:val="52"/>"#),
        paragraph("Subtitle", "Subtitle", r#"<w:spacing w:after="360"/>"#, r#"<w:color w:val="5F6B78"/><w:sz w:val="26"/>"#),
        paragraph("ListParagraph", "List Paragraph", r#"<w:spacing w:after="60"/>"#, ""),
        paragraph("Quote", "Quote", &format!(r#"<w:pBdr><w:left w:val="single" w:sz="18" w:space="10" w:color="{accent}"/></w:pBdr><w:ind w:left="284"/>"#), r#"<w:i/><w:color w:val="4A5562"/>"#),
        paragraph("Code", "Code", r#"<w:shd w:val="clear" w:color="auto" w:fill="F3F5F7"/><w:spacing w:before="60" w:after="160" w:line="240" w:lineRule="auto"/>"#, r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="19"/>"#),
        paragraph("Cell", "Table Text", r#"<w:spacing w:before="40" w:after="40" w:line="240" w:lineRule="auto"/>"#, r#"<w:sz w:val="20"/>"#),
        paragraph("Caption", "caption", r#"<w:spacing w:after="200"/><w:jc w:val="center"/>"#, r#"<w:color w:val="5F6B78"/><w:sz w:val="19"/>"#),
        paragraph("Footer", "footer", r#"<w:jc w:val="center"/>"#, r#"<w:color w:val="7A8592"/><w:sz w:val="18"/>"#),
        format!(r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="{accent}"/><w:u w:val="single"/></w:rPr></w:style>"#),
        r#"<w:style w:type="character" w:styleId="CodeLetters"><w:name w:val="Code Letters"/><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:shd w:val="clear" w:color="auto" w:fill="F3F5F7"/></w:rPr></w:style>"#.into(),
        format!(r#"<w:style w:type="table" w:styleId="Lines"><w:name w:val="Lines"/><w:tblPr><w:tblBorders>{}{}{}</w:tblBorders><w:tblCellMar><w:left w:w="100" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#, line("top"), line("bottom"), line("insideH")),
    ];
    format!("{XML}<w:styles {NS}>{}</w:styles>", all.concat())
}

/// The lists: one with points, and for each numbered one its own numbers.
fn numbering(lists: &[(usize, u64)]) -> String {
    let level = |i: usize, kind: &str, text: &str| {
        let left = 400 * (i + 1);
        format!(
            r#"<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="{kind}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr></w:lvl>"#
        )
    };
    let points: String = (0..9).map(|i| level(i, "bullet", ["•", "◦", "▪"][i % 3])).collect();
    let numbers: String = (0..9).map(|i| level(i, ["decimal", "lowerLetter", "lowerRoman"][i % 3], &format!("%{}.", i + 1))).collect();
    let mut nums = String::from(r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    for (i, (_, start)) in lists.iter().enumerate() {
        let from: String =
            (0..9).map(|l| format!(r#"<w:lvlOverride w:ilvl="{l}"><w:startOverride w:val="{start}"/></w:lvlOverride>"#)).collect();
        nums.push_str(&format!(r#"<w:num w:numId="{}"><w:abstractNumId w:val="1"/>{from}</w:num>"#, i + 2));
    }
    format!(
        r#"{XML}<w:numbering {NS}><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>{points}</w:abstractNum><w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="hybridMultilevel"/>{numbers}</w:abstractNum>{nums}</w:numbering>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A document whose body is `body`, as Pi reads it.
    fn said(body: &str, others: &[(&str, &str)]) -> String {
        let mut files =
            vec![("word/document.xml".to_owned(), format!("<w:document {NS}><w:body>{body}</w:body></w:document>").into_bytes())];
        let mut links = String::new();
        for (name, xml) in others {
            links.push_str(&format!(r#"<Relationship Id="{name}" Type="{REL}/{name}" Target="{name}.xml"/>"#));
            files.push((format!("word/{name}.xml"), format!("<w:{name} {NS}>{xml}</w:{name}>").into_bytes()));
        }
        files.push(("word/_rels/document.xml.rels".into(), format!("<Relationships>{links}</Relationships>").into_bytes()));
        read(&Zip::new(pack(&files)).unwrap()).unwrap()
    }

    #[test]
    fn signs_notes_and_repeated_rows_are_not_lost() {
        let t = |text: &str| format!("<w:r><w:t>{text}</w:t></w:r>");
        let body = format!(
            r#"<w:p>{}<w:r><w:sym w:font="Symbol" w:char="F0B1"/><w:sym w:font="Wingdings" w:char="F0FE"/><w:sym w:font="Symbol" w:char="F0F0"/></w:r>{}<w:r><w:br w:type="page"/><w:footnoteReference w:id="2"/></w:r></w:p>"#,
            t("5"),
            t("2")
        );
        assert_eq!(
            said(
                &body,
                &[(
                    "footnotes",
                    r#"<w:footnote w:type="separator" w:id="0"/><w:footnote w:id="2"><w:p><w:r><w:t>Net of tax</w:t></w:r></w:p></w:footnote>"#
                )]
            ),
            "5±☑□2\n (note: Net of tax)"
        );
        let m = |text: &str| format!("<m><t>{text}</t></m>");
        assert_eq!(
            said(
                &format!(
                    "<w:p><f><num>{}</num><den>{}</den></f><sSup><e>{}</e><sup>{}</sup></sSup></w:p>",
                    m("1"),
                    m("a+b"),
                    m("x"),
                    m("2")
                ),
                &[]
            ),
            "1/(a+b)x^2"
        );
        // Clauses keep their number, whatever is between them.
        let item = |level: u8, text: &str| {
            format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr>{}</w:p>"#, t(text))
        };
        let words = format!("<w:p>{}</w:p>", t("words"));
        let clauses =
            [item(0, "A"), words.clone(), item(0, "B"), item(1, "in"), item(1, "in"), words, item(0, "C"), item(1, "in")].concat();
        let numbering = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#;
        assert_eq!(said(&clauses, &[("numbering", numbering)]), "1. A\n\nwords\n\n2. B\n   1. in\n   2. in\n\nwords\n\n3. C\n   1. in");
        // A text box in a cell is read once.
        let text_box = format!(
            "<w:r><Choice><w:txbxContent><w:p>{0}</w:p></w:txbxContent></Choice><Fallback><w:txbxContent><w:p>{0}</w:p></w:txbxContent></Fallback></w:r>",
            t("Box")
        );
        assert_eq!(said(&format!("<w:tbl><w:tr><w:tc><w:p>{text_box}</w:p></w:tc></w:tr></w:tbl>"), &[]), "|Box|\n|-|");
        let row = |text: &str| format!("<w:tr><w:tc><w:p>{}</w:p></w:tc></w:tr>", t(text));
        let table = format!("<w:tbl>{}<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt></w:tbl>", row("Head"), row("Repeated"));
        assert_eq!(said(&table, &[]), "|Head|\n|-|\n|Repeated|");
    }

    #[test]
    fn a_table_is_no_larger_than_what_it_holds() {
        let rows: Vec<Vec<String>> = std::iter::once(vec![String::new(); 2000]).chain((0..2000).map(|_| vec![])).collect();
        assert!(markdown_table(&rows).len() < 20_000);
        let wide = vec![vec![vec![Run { text: "x".into(), ..Default::default() }]; 70]; 2];
        let mut left = vec![];
        let bytes = make(&Look::default(), &[Block::Table(wide)], Path::new("."), &mut left);
        assert_eq!(Zip::new(bytes).unwrap().text("word/document.xml").unwrap().matches("<w:gridCol").count(), 63);
        assert!(left[0].contains("63 columns"));
    }

    #[test]
    fn a_document_made_is_read_back_as_it_was_written() {
        let text = "# Plan\n\nA **bold** and *thin* word, a [link](https://a.b/c).\n\n- one\n- two\n   - under\n\n1. first\n2. second\n\n|Name|Price|\n|-|-|\n|Tea|3|\n\n> Said by one.\n\nPress `F5 * 2` now.\n\n```\nopen  07:30\n# close\n```\n\n## End\n\nLast & least <ok>";
        let made = make(&Look { title: "Hello".into(), ..Default::default() }, &source::blocks(text), Path::new("."), &mut vec![]);
        let zip = Zip::new(made).unwrap();
        // Each part is well formed.
        for name in
            ["[Content_Types].xml", "word/document.xml", "word/styles.xml", "word/numbering.xml", "word/footer1.xml", "docProps/core.xml"]
        {
            let xml = zip.text(name).unwrap();
            roxmltree::Document::parse(&xml).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        assert_eq!(read(&zip).unwrap(), format!("# Hello\n\n{text}"));
    }

    #[test]
    fn a_picture_goes_in_and_comes_back() {
        let dir = std::env::temp_dir().join(format!("pier-word-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::new(40, 20).save(dir.join("p.png")).unwrap();
        let mut left = vec![];
        let blocks = source::blocks("Before\n\n![A box](p.png)\n\n![](no.png)\n\n![](https://a.b/c.png)\n\nAfter");
        let zip = Zip::new(make(&Look::default(), &blocks, &dir, &mut left)).unwrap();
        assert_eq!(left.len(), 2, "{left:?}");
        assert_eq!(read(&zip).unwrap(), "Before\n\n[picture]\n\nA box\n\nAfter");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
