//! Documents: Word, Excel and PowerPoint files and PDFs, shown in Pier, read by Pi as short text, and made from Markdown.

pub mod page;
#[cfg(windows)]
pub mod pdf;
pub mod sheet;
pub mod slides;
pub mod source;
pub mod word;
pub mod zip;

use roxmltree::Node;
use std::collections::HashMap;
use std::path::Path;

pub type Rgb = [u8; 3];

/// `text` as XML, unless it was crafted to fill the memory (each `<a/>` takes 70 bytes) or the stack (its reading goes as
/// deep as it does).
fn xml(text: &str) -> Result<roxmltree::Document<'_>, String> {
    if text.bytes().filter(|b| matches!(b, b'<' | b'=')).count() > 20_000_000 {
        return Err("Too big to open here.".into());
    }
    let (mut at, mut depth) = (0, 0i32);
    while let Some(start) = text[at..].find('<').map(|i| at + i) {
        let rest = &text[start..];
        let skip = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")].iter().find(|(s, _)| rest.starts_with(s));
        let end = if let Some((_, end)) = skip {
            rest.find(end)
        } else {
            // A `>` between quotes ends nothing.
            let mut quote = None;
            let end = rest.bytes().position(|b| match (quote, b) {
                (Some(q), _) => {
                    quote = quote.filter(|_| b != q);
                    false
                }
                (_, b'"' | b'\'') => {
                    quote = Some(b);
                    false
                }
                _ => b == b'>',
            });
            depth += match end {
                _ if rest.starts_with("</") => -1,
                Some(i) if rest.as_bytes()[i - 1] == b'/' => 0,
                _ => 1,
            };
            end
        };
        if depth > 500 {
            return Err("The file is damaged.".into());
        }
        let Some(end) = end else { break };
        at = start + end + 1;
    }
    roxmltree::Document::parse(text).map_err(|e| format!("The file is damaged: {e}"))
}

/// `work` with room for what goes deep: XML in XML, a formula that reads the one above it, and so on. Out of stack, all of
/// Pier would end; a defect in the reading ends only this.
pub fn roomy<T: Send>(work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        let thread = std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, work).map_err(|e| e.to_string())?;
        thread.join().unwrap_or_else(|_| Err("Something in this file stopped Pier's reading of it.".into()))
    })
}

/// The colours of a theme, by name (`accent1`, `dk1`…).
fn theme(xml: &str) -> HashMap<String, Rgb> {
    let Ok(xml) = self::xml(xml) else { return HashMap::new() };
    let Some(scheme) = xml.descendants().find(|n| n.tag_name().name() == "clrScheme") else { return HashMap::new() };
    let color = |n: Node| {
        let c = n.first_element_child()?;
        Some((n.tag_name().name().to_owned(), rgb(c.attribute("lastClr").or(c.attribute("val"))?)?))
    };
    scheme.children().filter_map(color).collect()
}

/// `RRGGBB`, or with the opacity Excel puts before.
fn rgb(hex: &str) -> Option<Rgb> {
    let hex = hex.get(hex.len().checked_sub(6)?..)?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// `k` of the way to white; to black below 0.
fn toned(c: Rgb, k: f64) -> Rgb {
    let to = if k > 0.0 { 255.0 } else { 0.0 };
    c.map(|v| (f64::from(v) + (to - f64::from(v)) * k.abs().min(1.0)).round() as u8)
}

/// Whether white letters read better on `c` than black ones.
pub fn is_dark(c: Rgb) -> bool {
    f64::from(c[0]) * 0.299 + f64::from(c[1]) * 0.587 + f64::from(c[2]) * 0.114 < 150.0
}

/// What a file is, by its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Word,
    Excel,
    PowerPoint,
    Pdf,
}

/// Larger files are not read.
const BIGGEST: u64 = 200 * 1024 * 1024;

pub fn kind(path: &Path) -> Option<Kind> {
    match path.extension()?.to_string_lossy().to_ascii_lowercase().as_str() {
        "docx" | "docm" | "dotx" => Some(Kind::Word),
        "xlsx" | "xlsm" | "xltx" => Some(Kind::Excel),
        "pptx" | "pptm" | "potx" | "ppsx" => Some(Kind::PowerPoint),
        "pdf" if cfg!(windows) => Some(Kind::Pdf),
        _ => None,
    }
}

/// The bytes of the document at `path`.
pub fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("Cannot read it: {e}"))?.len();
    if size > BIGGEST {
        return Err(format!("Too big to open here ({} MB).", size / (1024 * 1024)));
    }
    std::fs::read(path).map_err(|e| format!("Cannot read it: {e}"))
}

/// The document at `path` as Pi reads it.
pub fn text(path: &Path) -> Result<String, String> {
    text_of(path, bytes(path)?)
}

/// The same with the `bytes` it is to have.
pub fn text_of(path: &Path, bytes: Vec<u8>) -> Result<String, String> {
    roomy(|| said(path, bytes))
}

/// Longer lines of a document's text are cut in several, to be compared and read.
const LINE: usize = 120;

/// What changed in the words of the document `path`, as a diff: a sentence a line, a row of cells a line. `old`: `None`
/// for one just made.
pub fn compared(path: &Path, old: Option<Vec<u8>>, new: Vec<u8>) -> String {
    let words = |bytes| text_of(path, bytes).map(|text| laid(&text, kind(path) == Some(Kind::Excel)));
    let is_new = old.is_none();
    match (old.map_or(Ok(String::new()), words), words(new)) {
        (Ok(old), Ok(new)) => match crate::session::diff::unified(&old, &new) {
            same if same.is_empty() && is_new => "(New, with no words in it.)".into(),
            // Its looks, or what Pier does not read: the top and the foot of Word's pages, hidden sheets…
            same if same.is_empty() => "(Changed, but not in the words Pier reads.)".into(),
            diff => diff,
        },
        (Err(why), _) | (_, Err(why)) => format!("(Not compared: {why})"),
    }
}

/// A document's text in short lines: a paragraph is one line of it, where one word changed would be lost.
fn laid(text: &str, cells: bool) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if let Some(formulas) = line.strip_prefix("Formulas: ").filter(|_| cells) {
            out.push_str("Formulas:\n");
            formulas.split("; ").for_each(|f| out.extend([f, "\n"]));
            continue;
        }
        let mut from = 0;
        let mut put = |to: usize| {
            out.push_str(line[from..to].trim_end());
            out.push('\n');
            from = to;
        };
        // Where the line began, where it may be cut last, and how many letters it has.
        let (mut cut, mut letters) = (0, 0);
        for (i, c) in line.char_indices() {
            letters += 1;
            let end = i + c.len_utf8();
            let before = line[..i].chars().next_back();
            // Not after the number of a list, nor a short "Mr.".
            let ended = !cells && letters > 20 && matches!(before, Some('.' | '!' | '?'));
            if c == ' ' && ended {
                put(end);
                (cut, letters) = (end, 0);
            } else if matches!(c, ' ' | ',') {
                if letters > LINE && cut > 0 {
                    put(cut);
                    letters = line[cut..end].chars().count();
                }
                cut = end;
            }
        }
        put(line.len());
    }
    out
}

/// Whether the Office file `bytes` has a digital signature.
pub fn is_signed(bytes: &[u8]) -> bool {
    zip::Zip::new(bytes.to_vec()).is_ok_and(|zip| zip.has("_xmlsignatures/"))
}

fn said(path: &Path, bytes: Vec<u8>) -> Result<String, String> {
    let kind = kind(path).ok_or("Not a document Pier reads.")?;
    Ok(match kind {
        Kind::Word => word::read(&zip::Zip::new(bytes)?)?,
        Kind::Excel => sheet::text(&sheet::read(&zip::Zip::new(bytes)?)?),
        Kind::PowerPoint => slides::text(&slides::read(&zip::Zip::new(bytes)?)?),
        #[cfg(windows)]
        Kind::Pdf => {
            pdf::start();
            pdf::text(&bytes)?
        }
        #[cfg(not(windows))]
        Kind::Pdf => return Err("PDFs are read on Windows only.".into()),
    })
}

/// Makes the document `to` from the text `from`; what was made, with what could not go in.
pub fn make(from: &Path, to: &Path) -> Result<String, String> {
    roomy(|| made(from, to))
}

fn made(from: &Path, to: &Path) -> Result<String, String> {
    let kind = kind(to).ok_or("`path` must end with .docx, .xlsx, .pptx or .pdf.")?;
    // `notes.txt:x.docx` is a hidden part of notes.txt.
    if crate::text::file_name(to).contains(':') {
        return Err("The name of a document cannot hold a colon.".into());
    }
    let source = String::from_utf8(bytes(from)?).map_err(|_| "`from` is not a text file.")?;
    let is_csv = from.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv") || e.eq_ignore_ascii_case("tsv"));
    let base = from.parent().unwrap_or(Path::new("."));
    let mut left = vec![];
    let (mut look, rest) = if is_csv { (source::Look::default(), source.as_str()) } else { source::look(&source) };
    let mut blocks = if is_csv { vec![] } else { source::blocks(rest) };
    // The only heading of its level, on top: the title.
    let tops = blocks.iter().filter(|b| matches!(b, source::Block::Heading(1, _))).count();
    if kind != Kind::PowerPoint
        && look.title.is_empty()
        && tops == 1
        && let Some(source::Block::Heading(1, words)) = blocks.first()
    {
        look.title = source::plain(words);
        blocks.remove(0);
    }
    if is_csv && kind != Kind::Excel {
        let words = |cell: String| vec![source::Run { text: cell, ..Default::default() }];
        blocks.push(source::Block::Table(sheet::csv(rest).into_iter().map(|row| row.into_iter().map(words).collect()).collect()));
    }
    let made = match kind {
        Kind::Word => word::make(&look, &blocks, base, &mut left),
        Kind::Excel => sheet::make(&look, rest, is_csv, &crate::text::file_name(&from.with_extension("")), &mut left)?,
        Kind::PowerPoint => slides::make(&look, &blocks, base, &mut left)?,
        #[cfg(windows)]
        Kind::Pdf => pdf::make(&look, &blocks, base, &mut left)?,
        #[cfg(not(windows))]
        Kind::Pdf => return Err("PDFs are made on Windows only.".into()),
    };
    crate::files::write_atomic(to, &made).map_err(|e| format!("Not written: {e}. If it is open in another program, close it there."))?;
    let mut said = format!("Made {} ({} KB).", crate::text::file_name(to), made.len().div_ceil(1024));
    if !left.is_empty() {
        let more = left.len().saturating_sub(8);
        left.truncate(8);
        said.push_str(&format!(" To check: {}{}.", left.join("; "), if more > 0 { format!("; {more} more") } else { String::new() }));
    }
    Ok(said)
}

/// What Pi's extension runs: `pier document read <file>`, `pier document make <from> <to>`. The exit code, if it is one of
/// these.
pub fn command(args: &[String]) -> Option<i32> {
    let done = match args {
        [d, verb, path] if d == "document" && verb == "read" => text(Path::new(path)),
        [d, verb, from, to] if d == "document" && verb == "make" => make(Path::new(from), Path::new(to)),
        _ => return None,
    };
    use std::io::Write;
    Some(match done {
        Ok(text) => i32::from(std::io::stdout().write_all(text.as_bytes()).is_err()),
        Err(why) => {
            let _ = std::io::stderr().write_all(why.as_bytes());
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_made_to_do_harm_is_refused() {
        assert!(xml("<a x='>'><!-- <b> --><b/><![CDATA[<c>]]></a>").is_ok());
        let nested = |n: usize| format!("{}{}", "<a>".repeat(n), "</a>".repeat(n));
        assert!(roomy(|| xml(&nested(400)).map(|_| ())).is_ok());
        assert_eq!(xml(&nested(200_000)).unwrap_err(), "The file is damaged.");
        assert!(roomy(|| -> Result<(), String> { panic!("a defect") }).is_err());
    }

    #[test]
    fn a_document_is_compared_by_sentences_and_by_rows() {
        let dir = std::env::temp_dir().join(format!("pier-compared-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let made = |name: &str, from: &str, text: &str| {
            std::fs::write(dir.join(from), text).unwrap();
            make(&dir.join(from), &dir.join(name)).unwrap();
            std::fs::read(dir.join(name)).unwrap()
        };
        let said = "The first sentence of all stays. This one was about été 1.5. The last one stays as well.";
        let old = made("a.docx", "a.md", said);
        let new = made("a.docx", "a.md", &said.replace("été", "winter"));
        let word = Path::new("a.docx");
        let diff = compared(word, Some(old.clone()), new);
        let changed: Vec<_> = diff.lines().filter(|l| l.starts_with(['-', '+'])).collect();
        assert_eq!(changed, ["-This one was about été 1.5.", "+This one was about winter 1.5."], "{diff}");
        assert!(compared(word, None, old.clone()).starts_with("@@ -0,0 +1,"));
        assert_eq!(compared(word, Some(old.clone()), old.clone()), "(Changed, but not in the words Pier reads.)");
        assert!(compared(word, Some(b"no".to_vec()), old).starts_with("(Not compared: "));

        let old = made("b.xlsx", "b.csv", "Tea,Price,Twice\nMint,3,=B2*2\nRose,5,=B3*2\n");
        let new = made("b.xlsx", "b.csv", "Tea,Price,Twice\nMint,3,=B2*2\nRose,6,12\n");
        let diff = compared(Path::new("b.xlsx"), Some(old), new);
        let changed: Vec<_> = diff.lines().filter(|l| l.starts_with(['-', '+'])).collect();
        assert_eq!(changed, ["-Rose,5,10", "+Rose,6,12", "-C3 =B3*2"], "{diff}");
        // No word is lost where a long line is cut.
        let long = "word ".repeat(200) + &"x".repeat(300) + " end";
        let lines = laid(&long, false);
        assert!(lines.lines().count() > 8 && lines.lines().filter(|l| l.len() > LINE + 10).count() <= 1, "{lines}");
        assert_eq!(lines.split_whitespace().collect::<Vec<_>>(), long.split_whitespace().collect::<Vec<_>>());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_picture_on_another_computer_is_never_touched() {
        for path in ["\\\\host\\share\\x.png", "//host/x.png", "%5C%5Chost/x.png", "http://host/x.png", "/\\host/x.png"] {
            assert!(source::picture(path, Path::new(".")).is_err_and(|e| e.starts_with("picture not on this computer")), "{path}");
        }
    }

    #[test]
    fn each_kind_is_made_from_one_text_and_read_back() {
        let dir = std::env::temp_dir().join(format!("pier-document-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("report.md");
        std::fs::write(&from, "# Tea report\n\n## Prices\n\nWhat each one costs in the shop.\n\n|Tea|Price|\n|-|-|\n|Mint|3|\n").unwrap();
        for name in ["r.docx", "r.xlsx", "r.pptx", "r.pdf"] {
            let to = dir.join(name);
            if kind(&to).is_none() {
                continue;
            }
            let said = make(&from, &to).unwrap();
            assert!(said.starts_with(&format!("Made {name} (")), "{said}");
            let read = text(&to).unwrap();
            assert!(read.contains("Mint") && read.contains("Price"), "{name}: {read}");
        }
        std::fs::write(dir.join("sums.csv"), "a,b\n1,=A2*2\n").unwrap();
        make(&dir.join("sums.csv"), &dir.join("sums.xlsx")).unwrap();
        assert_eq!(text(&dir.join("sums.xlsx")).unwrap(), "## sums (2 rows, columns A-B)\na,b\n1,2\nFormulas: B2 =A2*2\n\n");
        assert!(make(&from, &dir.join("r.txt")).is_err());
        std::fs::write(dir.join("bad.docx"), "no").unwrap();
        assert_eq!(text(&dir.join("bad.docx")).unwrap_err(), "The file is damaged.");
        assert_eq!(command(&["--model".into(), "x".into()]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
