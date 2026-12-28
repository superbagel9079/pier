//! What a document is made from: Markdown, with a few settings on top. Short to write, for Pi and for a person.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Letters of one look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

pub type Words = Vec<Run>;

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Words),
    Paragraph(Words),
    /// `list`: which list it is in, for its numbers to start again; `number`: the one it starts at, for a numbered one.
    Item {
        depth: u8,
        list: usize,
        number: Option<u64>,
        words: Words,
    },
    /// The first row is its head.
    Table(Vec<Vec<Words>>),
    Code {
        lang: String,
        text: String,
    },
    Quote(Words),
    Picture {
        path: String,
        alt: String,
    },
    Rule,
    PageBreak,
}

/// The settings on top: `---`, then `name: value` lines, then `---`.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub title: String,
    pub subtitle: String,
    pub font: Option<String>,
    pub accent: Option<String>,
    pub landscape: bool,
    pub letter: bool,
}

impl Look {
    /// Six hexadecimal digits.
    pub fn accent(&self) -> &str {
        self.accent.as_deref().unwrap_or("2F5D8C")
    }

    pub fn font(&self) -> &str {
        self.font.as_deref().unwrap_or("Calibri")
    }
}

/// The settings of `text`, and what comes after them.
pub fn look(text: &str) -> (Look, &str) {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let (mut look, mut named) = (Look::default(), false);
    let Some(rest) = text.strip_prefix("---").filter(|r| r.trim_start_matches([' ', '\r']).starts_with('\n')) else { return (look, text) };
    let mut at = text.len() - rest.len() + rest.find('\n').map_or(0, |n| n + 1);
    for line in text[at..].split_inclusive('\n') {
        at += line.len();
        if line.trim() == "---" {
            return (look, &text[at..]);
        }
        // The lines of a list (`tags:`, then `- tea`) belong to the setting above them.
        if line.trim().is_empty() || named && line.starts_with([' ', '\t', '-']) {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else { break };
        named = true;
        let value = value.trim().trim_matches(['"', '\'']).to_owned();
        match name.trim().to_lowercase().as_str() {
            "title" => look.title = value,
            "subtitle" | "author" | "date" if !value.is_empty() => {
                look.subtitle = if look.subtitle.is_empty() { value } else { format!("{} · {value}", look.subtitle) };
            }
            "font" => look.font = Some(value).filter(|v| !v.is_empty()),
            "accent" => {
                let hex = value.trim_start_matches('#').to_uppercase();
                look.accent = Some(hex).filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
            }
            "landscape" => look.landscape = matches!(value.as_str(), "true" | "yes"),
            "paper" => look.letter = value.eq_ignore_ascii_case("letter"),
            _ => {}
        }
    }
    (Look::default(), text) // not settings: a line across, then the text
}

pub fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// The blocks of `text`, in order.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = vec![];
    let mut words: Words = vec![];
    let mut style = Run::default();
    let (mut bold, mut italic, mut quote) = (0u32, 0u32, 0u32);
    // The lists it is in: which, and the number each is at.
    let mut lists: Vec<(usize, Option<u64>)> = vec![];
    let (mut count, mut heading, mut item) = (0, None, false);
    type Pair = Option<(String, String)>;
    let (mut code, mut table, mut picture): (Pair, Option<Vec<Vec<Words>>>, Pair) = (None, None, None);
    fn close(out: &mut Vec<Block>, words: &mut Words, lists: &[(usize, Option<u64>)], item: &mut bool, quote: bool) {
        while words.last().is_some_and(|w| w.text.trim().is_empty()) {
            words.pop();
        }
        if words.is_empty() {
            return;
        }
        let words = std::mem::take(words);
        out.push(match lists.last() {
            Some(&(list, number)) if std::mem::take(item) => Block::Item { depth: (lists.len() - 1).min(8) as u8, list, number, words },
            _ if quote => Block::Quote(words),
            _ if words.len() == 1 && matches!(words[0].text.trim(), "\\newpage" | "\\pagebreak") => Block::PageBreak,
            _ => Block::Paragraph(words),
        });
    }
    let mut note = false; // in a `<!-- … -->`, which comes line by line
    for event in Parser::new_ext(text, options()) {
        if let Event::Html(h) = &event {
            let inside = note || h.trim_start().starts_with("<!--");
            note = inside && !h.contains("-->");
            if inside {
                continue;
            }
        }
        if matches!(event, Event::End(TagEnd::HtmlBlock)) {
            note = false;
        }
        // Letters go to what is open: a picture's words, a code block, or the line.
        let letters = match &event {
            Event::Text(t) => Some(t.as_ref()),
            Event::SoftBreak => Some(" "),
            Event::HardBreak => Some("\n"),
            Event::InlineHtml(h) if h.starts_with("<br") => Some("\n"),
            // Nothing is drawn from HTML: what looks like it stays as written, notes left out.
            Event::InlineHtml(h) | Event::Html(h) if !h.starts_with("<!--") => Some(h.as_ref()),
            Event::TaskListMarker(done) => Some(if *done { "☑ " } else { "☐ " }),
            _ => None,
        };
        if let Some(letters) = letters {
            if let Some((_, alt)) = &mut picture {
                alt.push_str(letters);
            } else if let Some((_, text)) = &mut code {
                text.push_str(letters);
            } else {
                add(&mut words, &style, letters);
            }
            continue;
        }
        match event {
            Event::Code(t) => add(&mut words, &Run { code: true, ..style.clone() }, &t),
            Event::Rule => out.push(Block::Rule),
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    _ => 4,
                });
            }
            Event::End(TagEnd::Heading(_)) => out.push(Block::Heading(heading.take().unwrap_or(1), std::mem::take(&mut words))),
            Event::End(TagEnd::Paragraph | TagEnd::HtmlBlock) => close(&mut out, &mut words, &lists, &mut item, quote > 0),
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote -= 1,
            Event::Start(Tag::List(start)) => {
                close(&mut out, &mut words, &lists, &mut item, false);
                count += 1;
                lists.push((count, start));
            }
            Event::End(TagEnd::List(_)) => drop(lists.pop()),
            Event::Start(Tag::Item) => item = true,
            Event::End(TagEnd::Item) => {
                close(&mut out, &mut words, &lists, &mut item, false);
                item = false;
                if let Some((_, Some(n))) = lists.last_mut() {
                    *n += 1;
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                close(&mut out, &mut words, &lists, &mut item, false);
                let lang = if let CodeBlockKind::Fenced(lang) = kind { lang.into_string() } else { String::new() };
                code = Some((lang, String::new()));
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((lang, text)) = code.take() {
                    out.push(Block::Code { lang, text: text.trim_end().to_owned() });
                }
            }
            Event::Start(Tag::Table(_)) => table = Some(vec![]),
            Event::End(TagEnd::Table) => out.extend(table.take().map(Block::Table)),
            Event::Start(Tag::TableHead | Tag::TableRow) => table.iter_mut().for_each(|t| t.push(vec![])),
            Event::End(TagEnd::TableCell) => {
                if let Some(row) = table.as_mut().and_then(|t| t.last_mut()) {
                    row.push(std::mem::take(&mut words));
                }
            }
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold -= 1,
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic -= 1,
            Event::Start(Tag::Strikethrough) => style.strike = true,
            Event::End(TagEnd::Strikethrough) => style.strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => style.link = Some(dest_url.into_string()),
            Event::End(TagEnd::Link) => style.link = None,
            Event::Start(Tag::Image { dest_url, .. }) => picture = Some((dest_url.into_string(), String::new())),
            Event::End(TagEnd::Image) => {
                if let Some((path, alt)) = picture.take() {
                    if table.is_some() {
                        add(&mut words, &style, &alt);
                    } else {
                        close(&mut out, &mut words, &lists, &mut item, quote > 0);
                        out.push(Block::Picture { path, alt });
                    }
                }
            }
            _ => {}
        }
        (style.bold, style.italic) = (bold > 0, italic > 0);
    }
    out
}

fn add(words: &mut Words, style: &Run, text: &str) {
    match words.last_mut() {
        Some(last) if Run { text: String::new(), ..last.clone() } == *style => last.text.push_str(text),
        _ => words.push(Run { text: text.to_owned(), ..style.clone() }),
    }
}

/// The letters of `words`.
pub fn plain(words: &[Run]) -> String {
    words.iter().map(|w| w.text.as_str()).collect()
}

/// `text` for XML, without the control letters it does not allow.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if (c as u32) < 32 && !matches!(c, '\n' | '\t') => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A picture to put in a document: its bytes, the end of its name, its size in pixels.
pub struct Picture {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
}

/// The picture at `path`, seen from `base`. Never one from the web: making a document sends nothing out.
pub fn picture(path: &str, base: &std::path::Path) -> Result<Picture, String> {
    // `\\\\server\\x.png` too: reading it would give that computer the name and the password's print of the user.
    let network = path
        .replace("%5C", "\\")
        .replace("%5c", "\\")
        .replace("%2F", "/")
        .replace("%2f", "/")
        .trim_start()
        .replace('\\', "/")
        .starts_with("//");
    if path.contains("://") || path.starts_with("data:") || network {
        return Err(format!("picture not on this computer: {}", path.chars().take(80).collect::<String>()));
    }
    let file = base.join(path.replace("%20", " "));
    let bytes = super::bytes(&file).map_err(|_| format!("no picture at {path}"))?;
    let ext = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpeg",
        Ok(image::ImageFormat::Bmp) => "bmp",
        _ => return Err(format!("only PNG, JPEG and BMP pictures can go in: {path}")),
    };
    let size = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    let (width, height) = size.filter(|(w, h)| *w > 0 && *h > 0).ok_or_else(|| format!("damaged picture: {path}"))?;
    Ok(Picture { bytes, ext, width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_and_the_blocks_are_read() {
        let (l, rest) = look("---\ntitle: \"Report: 2026\"\nauthor: Ann\naccent: #ff0000\nlandscape: yes\n---\n# One\n");
        assert_eq!((l.title.as_str(), l.subtitle.as_str(), l.accent(), l.landscape), ("Report: 2026", "Ann", "FF0000", true));
        assert_eq!(rest, "# One\n");
        let (l, rest) = look("---\ntitle: Tea\ntags:\n  - a\n- b\ndate: 2026-01-01\n---\nText");
        assert_eq!((l.title.as_str(), l.subtitle.as_str(), rest), ("Tea", "2026-01-01", "Text"));
        // A note to oneself never goes out with the document.
        assert_eq!(blocks("One\n\n<!--\nsecret\n-->\n\nTwo\n\n<!-- a\nb -->\n\n<!-- c -->\n"), blocks("One\n\nTwo"));
        assert_eq!(look("---\n\nA line across, then words.").1, "---\n\nA line across, then words.");

        let b = blocks(
            "# T\n\nA **b** `c` [d](https://e.f)\n\n3. one\n   - in\n4. two\n\n| a | b |\n|--|--|\n| 1 | **2** |\n\n![alt](p.png)\n\n> q\n\n\\newpage\n",
        );
        assert_eq!(b[0], Block::Heading(1, vec![Run { text: "T".into(), ..Default::default() }]));
        let Block::Paragraph(words) = &b[1] else { panic!("{b:?}") };
        assert!(words[1].bold && words[3].code && words[5].link.as_deref() == Some("https://e.f"), "{words:?}");
        let items: Vec<_> = b
            .iter()
            .filter_map(|b| if let Block::Item { depth, number, words, .. } = b { Some((*depth, *number, plain(words))) } else { None })
            .collect();
        assert_eq!(items, [(0, Some(3), "one".into()), (1, None, "in".into()), (0, Some(4), "two".into())]);
        let Block::Table(rows) = &b[5] else { panic!("{b:?}") };
        assert!(rows.len() == 2 && rows[1][1][0].bold);
        assert_eq!(b[6], Block::Picture { path: "p.png".into(), alt: "alt".into() });
        assert!(matches!(&b[7..], [Block::Quote(_), Block::PageBreak]), "{b:?}");
        assert_eq!(escape("a<b>\u{1}&\""), "a&lt;b&gt;&amp;&quot;");
    }
}
