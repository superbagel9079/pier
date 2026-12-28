//! A Word file as pages one can type in: a web page, with the looks the file asks for, that page.js lays out in sheets of
//! paper (WebView2 draws it: src/app/paper.rs). What was typed there goes back in the file paragraph by paragraph, all
//! else kept byte for byte (`save`, at the end). Where a thing is in the file's XML is its name on both sides.

use super::source::escape;
use super::word::{attr, child, is, sign, symbol, val};
use super::zip::Zip;
use super::{Rgb, is_dark, rgb, toned};
use roxmltree::Node;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Only what Pier serves: nothing outside is reached, and no script but page.js runs.
pub const POLICY: &str =
    "default-src 'none'; img-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self'; base-uri 'none'; form-action 'none'";

pub struct Page {
    html: String,
    pictures: Vec<(&'static str, Arc<[u8]>)>,
}

impl Page {
    /// What the page asks for by its address; `colors`: Pier's.
    pub fn part(&self, path: &str, colors: &str) -> Option<(&'static str, Vec<u8>)> {
        Some(match path {
            "/" => ("text/html; charset=utf-8", self.html.replacen("{{colors}}", colors, 1).into_bytes()),
            "/page.js" => ("text/javascript; charset=utf-8", include_bytes!("page.js").to_vec()),
            "/page.css" => ("text/css; charset=utf-8", include_bytes!("page.css").to_vec()),
            _ => {
                let (kind, bytes) = self.pictures.get(path.strip_prefix("/m/")?.parse::<usize>().ok()?)?;
                (kind, bytes.to_vec())
            }
        })
    }
}

/// A length: twentieths of a point, or with its unit.
fn points(v: &str) -> Option<f32> {
    let units = [("pt", 1.0), ("in", 72.0), ("cm", 28.35), ("mm", 2.835), ("pc", 12.0)];
    let n = match units.iter().find_map(|(unit, by)| Some((v.strip_suffix(unit)?, by))) {
        Some((n, by)) => n.parse::<f32>().ok()? * by,
        None => v.parse::<f32>().ok()? / 20.0,
    };
    n.is_finite().then_some(n.clamp(-5000.0, 5000.0))
}

fn length(node: Node, name: &str) -> Option<f32> {
    points(attr(node, name)?)
}

/// Lengths of drawings.
fn emu(node: Node, name: &str) -> Option<f32> {
    Some((attr(node, name)?.trim().parse::<f64>().ok()? / 12700.0).clamp(-10000.0, 10000.0) as f32)
}

/// `<w:b/>`, `<w:b w:val="0"/>`.
fn on(props: Node, name: &str) -> Option<bool> {
    child(props, name).map(|n| !matches!(attr(n, "val"), Some("0" | "false" | "off" | "none")))
}

fn hex(v: &str) -> Option<String> {
    (v.len() == 6).then(|| rgb(v)).flatten().map(|_| format!("#{v}"))
}

fn css_color(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The looks of letters: what is asked for, nothing for the rest.
#[derive(Clone, Default)]
struct Ink {
    font: Option<String>,
    size: Option<f32>,
    bold: Option<bool>,
    italic: Option<bool>,
    caps: Option<bool>,
    small: Option<bool>,
    hidden: Option<bool>,
    strike: Option<bool>,
    line: Option<&'static str>,
    color: Option<String>,
    back: Option<String>,
    raised: Option<&'static str>,
    lift: Option<f32>,
    space: Option<f32>,
}

/// A border, as CSS writes one.
type Border = String;

/// The looks of a paragraph.
#[derive(Clone, Default)]
struct Look {
    before: Option<f32>,
    after: Option<f32>,
    /// Its lines: times the font's own, or (`true`) at least, or (`false`) exactly that high.
    line: Option<f32>,
    high: Option<(bool, f32)>,
    left: Option<f32>,
    right: Option<f32>,
    first: Option<f32>,
    align: Option<&'static str>,
    /// From right to left.
    rtl: Option<bool>,
    keep_next: Option<bool>,
    keep_lines: Option<bool>,
    new_page: Option<bool>,
    alone: Option<bool>,
    tight: Option<bool>,
    back: Option<String>,
    borders: [Option<(Border, f32)>; 4],
    tabs: Vec<(f32, String, String)>,
    list: Option<(String, u8)>,
}

/// The looks of a table, or of a part of it (its first row, every other one).
#[derive(Clone, Default)]
struct TableLook {
    ink: Ink,
    look: Look,
    /// Top, right, bottom, left, between the rows, between the columns.
    borders: [Option<Border>; 6],
    margins: [Option<f32>; 4],
    back: Option<String>,
    middle: Option<&'static str>,
    parts: HashMap<String, TableLook>,
}

macro_rules! over {
    ($under:ident, $top:ident, $($name:ident)*) => { $( if $top.$name.is_some() { $under.$name = $top.$name.clone(); } )* };
}

impl Ink {
    fn over(&mut self, top: &Self) {
        over!(self, top, font size bold italic caps small hidden strike line color back raised lift space);
    }
}

impl Look {
    fn over(&mut self, top: &Self) {
        over!(self, top, before after line high left right first align rtl keep_next keep_lines new_page alone tight back list);
        if top.line.is_some() {
            self.high = None;
        }
        for (under, top) in self.borders.iter_mut().zip(&top.borders).filter(|(_, t)| t.is_some()) {
            under.clone_from(top);
        }
        for tab in &top.tabs {
            self.tabs.retain(|t| (t.0 - tab.0).abs() > 0.5);
            if tab.1 != "clear" {
                self.tabs.push(tab.clone());
            }
        }
        self.tabs.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
}

impl TableLook {
    fn over(&mut self, top: &Self) {
        self.ink.over(&top.ink);
        self.look.over(&top.look);
        over!(self, top, back middle);
        for (under, top) in self.borders.iter_mut().zip(&top.borders).filter(|(_, t)| t.is_some()) {
            under.clone_from(top);
        }
        for (under, top) in self.margins.iter_mut().zip(&top.margins).filter(|(_, t)| t.is_some()) {
            *under = *top;
        }
        for (name, part) in &top.parts {
            self.parts.entry(name.clone()).or_default().over(part);
        }
    }
}

fn border(node: Node) -> Border {
    let kind = match attr(node, "val").unwrap_or("none") {
        "nil" | "none" => return "none".into(),
        "double" | "triple" | "thinThickSmallGap" | "thickThinSmallGap" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => "dashed",
        _ => "solid",
    };
    let size = attr(node, "sz").and_then(|s| s.parse::<f32>().ok()).unwrap_or(4.0) / 8.0;
    let size = if kind == "double" { size * 3.0 } else { size }.clamp(0.25, 12.0);
    format!("{size}pt {kind} {}", attr(node, "color").and_then(hex).unwrap_or("#000".into()))
}

/// The background of a paragraph, a cell or letters.
fn shade(props: Node) -> Option<String> {
    let shd = child(props, "shd")?;
    let fill = attr(shd, "fill").and_then(hex);
    // `solid` is all in the colour of its pattern.
    if attr(shd, "val") == Some("solid") { attr(shd, "color").and_then(hex).or(fill) } else { fill }.or(Some("none".into()))
}

/// A style: what it is based on, and what it asks for.
#[derive(Default)]
struct Style {
    name: String,
    kind: String,
    based: Option<String>,
    next: Option<String>,
    listed: bool,
    ink: Ink,
    look: Look,
    table: TableLook,
}

/// A level of a list.
#[derive(Clone, Default)]
struct Level {
    start: i64,
    kind: String,
    text: String,
    then: String,
    right: bool,
    look: Look,
    ink: Ink,
}

struct List {
    /// The lists of one kind count together, unless one starts again.
    kind: String,
    levels: Vec<Level>,
    again: [Option<i64>; 9],
}

struct Maker<'a> {
    zip: &'a Zip,
    links: HashMap<String, (String, String)>,
    theme: HashMap<String, Rgb>,
    /// The theme's fonts, for headings and for text.
    fonts: [String; 2],
    /// The fonts with serifs, and those all of one width, by the file's own table.
    families: HashMap<String, &'static str>,
    ink: Ink,
    look: Look,
    styles: HashMap<String, Style>,
    usual: String,
    lists: HashMap<String, List>,
    /// Older files hang a table's edge out by its margin.
    is_old: bool,
    /// The CSS already written, by its number.
    classes: HashMap<String, usize>,
    /// What the layout needs to know of each class of paragraph.
    known: HashMap<usize, Value>,
    /// The fonts asked for, whose lines page.js measures.
    asked: Vec<String>,
    pictures: Vec<(&'static str, Arc<[u8]>)>,
    seen: HashMap<String, usize>,
    /// The notes named so far, in order.
    notes: Vec<(bool, String)>,
    /// In a header, a note, a drawing or a field: shown, not to be typed in.
    still: bool,
    /// How many fields are open here, and the paragraph the first of them starts in.
    open: i32,
    group: usize,
    /// The looks the table around gives.
    table: Option<(Look, Ink)>,
    depth: u32,
}

/// The document as pages.
pub fn read(zip: &Zip) -> Result<Page, String> {
    let main = main(zip);
    let text = zip.text(&main).ok_or("This is not a Word file.")?;
    let xml = super::xml(&text)?;
    let body = child(xml.root_element(), "body").ok_or("This is not a Word file.")?;
    let links = zip.links(&main);
    let part = |kind: &str| links.values().find(|(k, _)| k == kind).and_then(|(_, to)| zip.text(to));
    let mut maker = Maker::new(zip, links.clone(), &part);
    let settings = part("settings").unwrap_or_default();
    let settings = super::xml(&settings).ok();
    let setting = |name: &str| settings.as_ref().and_then(|s| child(s.root_element(), name));
    maker.is_old = setting("compat")
        .and_then(|c| c.children().find(|n| attr(*n, "name") == Some("compatibilityMode")))
        .and_then(|n| attr(n, "val")?.parse::<u32>().ok())
        .is_none_or(|v| v < 15);
    let tab = setting("defaultTabStop").and_then(|n| length(n, "val")).filter(|t| *t > 1.0).unwrap_or(36.0);

    // The sections: each ends with the paragraph that holds its paper, the last with the document.
    let blocks: Vec<Node> = body.children().filter(Node::is_element).collect();
    let mut sections: Vec<(Vec<Node>, Option<Node>)> = vec![(vec![], None)];
    for node in blocks.iter().filter(|n| !is(n, "sectPr")) {
        let last = sections.last_mut().unwrap();
        last.0.push(*node);
        if let Some(sect) = child(*node, "pPr").filter(|_| is(node, "p")).and_then(|p| child(p, "sectPr")) {
            last.1 = Some(sect);
            sections.push((vec![], None));
        }
    }
    sections.last_mut().unwrap().1 = blocks.iter().rev().find(|n| is(n, "sectPr")).copied();
    sections.retain(|(blocks, _)| !blocks.is_empty());
    let (mut flows, mut papers): (Vec<String>, _) = (vec![], vec![]);
    let mut heads: [Value; 6] = std::array::from_fn(|_| Value::Null);
    let goes_on: Vec<bool> = sections.iter().map(|(_, s)| s.is_some_and(|s| val(s, "type") == Some("continuous"))).collect();
    for (i, (blocks, sect)) in sections.into_iter().enumerate() {
        let mut html = String::new();
        for node in blocks {
            maker.block(node, &mut html);
        }
        let columns = sect.and_then(|s| child(s, "cols"));
        if let Some(n) = columns.and_then(|c| attr(c, "num")?.parse::<u8>().ok()).filter(|n| (2..10).contains(n)) {
            let gap = columns.and_then(|c| length(c, "space")).unwrap_or(36.0);
            // Those of the last page are of one height only when something comes below.
            let fill = if goes_on.get(i + 1) == Some(&true) { "balance" } else { "auto" };
            html = format!("<div class=\"cols\" style=\"columns:{n};column-gap:{gap}pt;column-fill:{fill}\">{html}</div>");
        }
        // On the same page as the one before, with its paper.
        if let Some(last) = flows.last_mut().filter(|_| goes_on[i]) {
            last.push_str(&html);
            continue;
        }
        for (kind, at) in [("headerReference", 0), ("footerReference", 3)] {
            for n in sect.into_iter().flat_map(|s| s.children()).filter(|n| is(n, kind)) {
                let slot = at
                    + match attr(n, "type") {
                        Some("first") => 1,
                        Some("even") => 2,
                        _ => 0,
                    };
                heads[slot] = attr(n, "id").and_then(|id| links.get(id)).map_or(Value::Null, |(_, to)| maker.aside(to).into());
            }
        }
        let size = sect.and_then(|s| child(s, "pgSz"));
        let room = sect.and_then(|s| child(s, "pgMar"));
        let at = |node: Option<Node>, name: &str, or: f32| node.and_then(|n| length(n, name)).unwrap_or(or);
        let [w, h] = [("w", 612.0), ("h", 792.0)].map(|(name, or)| at(size, name, or).clamp(72.0, 4000.0));
        let edge = |name: &str| at(room, name, 72.0).abs();
        let first = sect.and_then(|s| child(s, "pgNumType")).and_then(|n| attr(n, "start")?.parse::<i64>().ok());
        papers.push(json!({
            "w": w, "h": h, "t": edge("top"), "r": edge("right"), "b": edge("bottom"), "l": edge("left") + at(room, "gutter", 0.0),
            "head": at(room, "header", 36.0), "foot": at(room, "footer", 36.0), "heads": heads,
            "title": sect.and_then(|s| on(s, "titlePg")).unwrap_or(false), "first": first,
        }));
        flows.push(html);
    }
    let flow = |html: &String| {
        let at = body.range().start;
        format!("<section><div class=\"sheets\" contenteditable=\"false\"></div><div class=\"flow\" data-c=\"{at}\">{html}</div></section>")
    };
    let flows: String = flows.iter().map(flow).collect();

    let mut notes: [Vec<String>; 2] = Default::default();
    let named = std::mem::take(&mut maker.notes);
    for (kind, is_end) in [("footnotes", false), ("endnotes", true)] {
        let Some((_, to)) = links.values().find(|(k, _)| k == kind) else { continue };
        let text = zip.text(to).unwrap_or_default();
        let xml = super::xml(&text).ok();
        let all: HashMap<&str, Node> =
            xml.iter().flat_map(|x| x.root_element().children()).filter_map(|n| Some((attr(n, "id")?, n))).collect();
        let mut own = zip.links(to);
        for (_, id) in named.iter().filter(|(end, _)| *end == is_end) {
            notes[usize::from(is_end)].push(all.get(id.as_str()).map(|n| maker.apart(*n, &mut own)).unwrap_or_default());
        }
    }
    let lists: HashMap<String, Value> = maker
        .lists
        .iter()
        .map(|(id, l)| {
            let levels: Vec<Value> = l.levels.iter().map(|v| json!([v.start, v.kind, v.text])).collect();
            (id.clone(), json!({"kind": l.kind, "levels": levels, "again": l.again}))
        })
        .collect();
    let mut styles: Vec<(String, String, Option<String>)> = maker
        .styles
        .iter()
        .filter(|(id, s)| s.kind == "paragraph" && (s.listed || **id == maker.usual))
        .map(|(id, s)| (id.clone(), s.name.clone(), s.next.clone()))
        .collect();
    styles.sort_by_key(|(id, name, _)| (*id != maker.usual, !name.to_lowercase().starts_with("heading"), name.to_lowercase()));
    let mut styles: Vec<Value> = styles
        .into_iter()
        .map(|(id, name, next)| {
            let (class, _) = maker.paragraph_class(None, &id);
            json!({"id": id, "name": name, "next": next, "class": class})
        })
        .collect();
    if styles.is_empty() {
        styles.push(json!({"id": "", "name": "Normal", "class": maker.paragraph_class(None, "").0}));
    }
    let data = json!({
        "papers": papers, "known": maker.known, "lists": lists, "styles": styles, "notes": notes, "tab": tab,
        "fonts": maker.asked, "usual": maker.usual, "even": setting("evenAndOddHeaders").is_some_and(|n| attr(n, "val") != Some("0")),
    });
    let mut sheet = maker.list_css();
    let mut css: Vec<(&String, &usize)> = maker.classes.iter().collect();
    css.sort_by_key(|(_, n)| **n);
    for (text, n) in css {
        sheet.push_str(&format!(".c{n}{{{text}}}\n"));
    }
    // What a file says stays in the sheet: `</style>` would end it.
    let sheet = sheet.replace('<', "\\3c ");
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"/page.css\"><style>{sheet}</style>\
         <script type=\"application/json\" id=\"colors\">{{{{colors}}}}</script>\
         <script type=\"application/json\" id=\"data\">{}</script></head>\
         <body><div id=\"bar\"></div><div id=\"desk\"><div id=\"doc\" contenteditable=\"true\" spellcheck=\"false\">{flows}</div></div><script src=\"/page.js\"></script></body></html>",
        data.to_string().replace('<', "\\u003c")
    );
    Ok(Page { html, pictures: maker.pictures })
}

fn main(zip: &Zip) -> String {
    zip.links("").into_values().find(|(kind, _)| kind == "officeDocument").map_or("word/document.xml".into(), |(_, to)| to)
}

impl<'a> Maker<'a> {
    fn new(zip: &'a Zip, links: HashMap<String, (String, String)>, part: &dyn Fn(&str) -> Option<String>) -> Self {
        let mut new = Self {
            zip,
            links,
            theme: HashMap::new(),
            fonts: ["Calibri Light".into(), "Calibri".into()],
            families: HashMap::new(),
            ink: Ink { font: Some("Times New Roman".into()), size: Some(10.0), ..Default::default() },
            look: Look::default(),
            styles: HashMap::new(),
            usual: String::new(),
            lists: HashMap::new(),
            is_old: false,
            classes: HashMap::new(),
            known: HashMap::new(),
            asked: vec![],
            pictures: vec![],
            seen: HashMap::new(),
            notes: vec![],
            still: false,
            open: 0,
            group: 0,
            table: None,
            depth: 0,
        };
        if let Some(text) = part("theme") {
            new.theme = super::theme(&text);
            if let Ok(xml) = super::xml(&text) {
                for (font, name) in new.fonts.iter_mut().zip(["majorFont", "minorFont"]) {
                    let found = xml.descendants().find(|n| is(n, name)).and_then(|n| child(n, "latin")).and_then(|n| attr(n, "typeface"));
                    if let Some(found) = found.filter(|f| !f.is_empty()) {
                        *font = found.to_owned();
                    }
                }
            }
        }
        if let Some(text) = part("fontTable")
            && let Ok(xml) = super::xml(&text)
        {
            for font in xml.root_element().children().filter(|n| is(n, "font")) {
                let kind = match val(font, "family") {
                    Some("roman") => "'Times New Roman',serif",
                    Some("modern") => "Consolas,monospace",
                    _ => continue,
                };
                new.families.extend(attr(font, "name").map(|n| (n.to_owned(), kind)));
            }
        }
        if let Some(text) = part("styles")
            && let Ok(xml) = super::xml(&text)
        {
            new.read_styles(xml.root_element());
        }
        if let Some(text) = part("numbering")
            && let Ok(xml) = super::xml(&text)
        {
            new.read_lists(xml.root_element());
        }
        new
    }

    // ---------------------------------------------------------------------------------------------------------- the looks

    fn read_ink(&self, props: Node) -> Ink {
        let font = child(props, "rFonts").and_then(|f| {
            let themed = attr(f, "asciiTheme").map(|t| self.fonts[usize::from(!t.starts_with("major"))].clone());
            themed.or(attr(f, "ascii").or(attr(f, "hAnsi")).map(str::to_owned))
        });
        let line = child(props, "u").and_then(|u| attr(u, "val")).map(|v| match v {
            "none" => "none",
            "double" | "wavyDouble" => "double",
            "dotted" | "dottedHeavy" => "dotted",
            "wave" | "wavyHeavy" => "wavy",
            v if v.contains("ash") || v.contains("dot") => "dashed",
            _ => "solid",
        });
        let marked = val(props, "highlight").map(|h| match h {
            "darkBlue" => "#000080".to_owned(),
            "darkCyan" => "#008080".into(),
            "darkGreen" => "#008000".into(),
            "darkMagenta" => "#800080".into(),
            "darkRed" => "#800000".into(),
            "darkYellow" => "#808000".into(),
            "darkGray" => "#808080".into(),
            "lightGray" => "#c0c0c0".into(),
            "green" => "#00ff00".into(),
            h if h.bytes().all(|b| b.is_ascii_alphabetic()) => h.into(),
            _ => "none".into(),
        });
        let half = |name: &str| val(props, name).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 2.0);
        Ink {
            font,
            size: half("sz").filter(|s| (0.5..=1000.0).contains(s)),
            bold: on(props, "b"),
            italic: on(props, "i"),
            caps: on(props, "caps"),
            small: on(props, "smallCaps"),
            hidden: on(props, "vanish"),
            strike: on(props, "strike").or(on(props, "dstrike")),
            line,
            color: val(props, "color").map(|v| hex(v).unwrap_or("var(--auto,#000)".into())),
            back: marked.or(shade(props)),
            raised: val(props, "vertAlign").map(|v| match v {
                "superscript" => "super",
                "subscript" => "sub",
                _ => "baseline",
            }),
            lift: half("position"),
            space: child(props, "spacing").and_then(|n| length(n, "val")),
        }
    }

    fn read_look(&self, props: Node) -> Look {
        let space = child(props, "spacing");
        let gap = |name: &str| {
            let auto = space.and_then(|s| attr(s, &format!("{name}Autospacing"))).is_some_and(|v| v != "0" && v != "false");
            if auto { Some(14.0) } else { space.and_then(|s| length(s, name)) }
        };
        let line = space.and_then(|s| Some((attr(s, "line")?.parse::<f32>().ok()?, attr(s, "lineRule").unwrap_or("auto"))));
        let ind = child(props, "ind");
        let side = |a: &str, b: &str| ind.and_then(|i| length(i, a).or(length(i, b)));
        let first = ind.and_then(|i| length(i, "hanging").map(|h| -h).or(length(i, "firstLine")));
        let edges = child(props, "pBdr");
        let edge = |name: &str| {
            let node = edges.and_then(|e| child(e, name))?;
            Some((border(node), attr(node, "space").and_then(|s| s.parse().ok()).unwrap_or(1.0)))
        };
        let tabs = child(props, "tabs").into_iter().flat_map(|t| t.children()).filter(|n| is(n, "tab"));
        let list = child(props, "numPr").and_then(|n| {
            let level = val(n, "ilvl").and_then(|l| l.parse::<u8>().ok()).unwrap_or(0).min(8);
            Some((val(n, "numId")?.to_owned(), level))
        });
        Look {
            before: gap("before"),
            after: gap("after"),
            line: line.filter(|(_, rule)| *rule == "auto").map(|(n, _)| (n / 240.0).clamp(0.05, 20.0)),
            high: line.filter(|(_, rule)| *rule != "auto").map(|(n, rule)| (rule == "atLeast", (n / 20.0).clamp(0.5, 1500.0))),
            left: side("left", "start"),
            right: side("right", "end"),
            first,
            align: val(props, "jc").map(|v| match v {
                "center" => "center",
                // From right to left, Word's "left" is where the lines start.
                "right" | "end" => "end",
                "both" | "distribute" | "thaiDistribute" => "justify",
                _ => "start",
            }),
            rtl: on(props, "bidi"),
            keep_next: on(props, "keepNext"),
            keep_lines: on(props, "keepLines"),
            new_page: on(props, "pageBreakBefore"),
            alone: on(props, "widowControl").map(|on| !on),
            tight: on(props, "contextualSpacing"),
            back: shade(props),
            borders: ["top", "right", "bottom", "left"].map(edge),
            tabs: tabs
                .filter_map(|t| {
                    let kind = attr(t, "val").unwrap_or("left").to_owned();
                    Some((length(t, "pos")?, kind, attr(t, "leader").unwrap_or_default().to_owned()))
                })
                .collect(),
            list,
        }
    }

    fn read_table_look(&self, node: Node) -> TableLook {
        let props = child(node, "tblPr");
        let cell = child(node, "tcPr");
        let edges = props.and_then(|p| child(p, "tblBorders")).or(cell.and_then(|c| child(c, "tcBorders")));
        let edge = |a: &str, b: &str| edges.and_then(|e| child(e, a).or(child(e, b))).map(border);
        let sides = props.and_then(|p| child(p, "tblCellMar")).or(cell.and_then(|c| child(c, "tcMar")));
        let side = |a: &str, b: &str| sides.and_then(|s| child(s, a).or(child(s, b))).and_then(|n| length(n, "w"));
        TableLook {
            ink: child(node, "rPr").map(|p| self.read_ink(p)).unwrap_or_default(),
            look: child(node, "pPr").map(|p| self.read_look(p)).unwrap_or_default(),
            borders: [
                edge("top", "top"),
                edge("right", "end"),
                edge("bottom", "bottom"),
                edge("left", "start"),
                edge("insideH", "insideH"),
                edge("insideV", "insideV"),
            ],
            margins: [side("top", "top"), side("right", "end"), side("bottom", "bottom"), side("left", "start")],
            back: cell.and_then(shade).or(props.and_then(shade)),
            middle: cell.and_then(|c| val(c, "vAlign")).map(|v| match v {
                "center" => "middle",
                "bottom" => "bottom",
                _ => "top",
            }),
            parts: HashMap::new(),
        }
    }

    fn read_styles(&mut self, root: Node) {
        if let Some(defaults) = child(root, "docDefaults") {
            let props = |a: &str, b: &str| child(defaults, a).and_then(|n| child(n, b));
            if let Some(p) = props("rPrDefault", "rPr") {
                let ink = self.read_ink(p);
                self.ink.over(&ink);
            }
            self.look = props("pPrDefault", "pPr").map(|p| self.read_look(p)).unwrap_or_default();
        }
        for style in root.children().filter(|n| is(n, "style")) {
            let Some(id) = attr(style, "styleId") else { continue };
            let kind = attr(style, "type").unwrap_or_default().to_owned();
            if kind == "paragraph" && attr(style, "default").is_some_and(|v| v != "0") {
                self.usual = id.to_owned();
            }
            let mut table = TableLook::default();
            if kind == "table" {
                table = self.read_table_look(style);
                for part in style.children().filter(|n| is(n, "tblStylePr")) {
                    table.parts.insert(attr(part, "type").unwrap_or_default().into(), self.read_table_look(part));
                }
            }
            let new = Style {
                name: val(style, "name").unwrap_or(id).to_owned(),
                kind,
                based: val(style, "basedOn").map(str::to_owned),
                next: val(style, "next").map(str::to_owned),
                listed: child(style, "qFormat").is_some(),
                ink: child(style, "rPr").map(|p| self.read_ink(p)).unwrap_or_default(),
                look: child(style, "pPr").map(|p| self.read_look(p)).unwrap_or_default(),
                table,
            };
            self.styles.insert(id.to_owned(), new);
        }
    }

    /// The style `id` after those it is based on.
    fn chain(&self, id: &str) -> Vec<&Style> {
        let mut out = vec![];
        let mut at = self.styles.get(id);
        while let Some(style) = at.filter(|_| out.len() < 20) {
            out.push(style);
            at = style.based.as_ref().and_then(|b| self.styles.get(b));
        }
        out.reverse();
        out
    }

    fn read_lists(&mut self, root: Node) {
        let mut kinds: HashMap<&str, Vec<Level>> = HashMap::new();
        let level = |l: Node| -> Option<(usize, Level)> {
            let at = attr(l, "ilvl")?.parse::<usize>().ok().filter(|l| *l < 9)?;
            let ink = child(l, "rPr").map(|p| self.read_ink(p)).unwrap_or_default();
            let font = ink.font.clone().unwrap_or_default().to_lowercase();
            let text = val(l, "lvlText").unwrap_or_default();
            // Points are letters of a font of signs.
            let is_sign = |c: char| ('\u{F000}'..'\u{F100}').contains(&c) || font.contains("dings") || font == "symbol";
            let text: String = text.chars().map(|c| if is_sign(c) { sign(c as u32, &font) } else { c }).collect();
            let mut ink = ink;
            if font.contains("dings") || font == "symbol" {
                ink.font = None;
            }
            Some((
                at,
                Level {
                    start: val(l, "start").and_then(|s| s.parse().ok()).unwrap_or(1),
                    kind: val(l, "numFmt").unwrap_or("decimal").to_owned(),
                    text,
                    then: val(l, "suff").unwrap_or("tab").to_owned(),
                    right: matches!(val(l, "lvlJc"), Some("right" | "end")),
                    look: child(l, "pPr").map(|p| self.read_look(p)).unwrap_or_default(),
                    ink,
                },
            ))
        };
        let mut lists = HashMap::new();
        for node in root.children() {
            if is(&node, "abstractNum") {
                let mut levels = vec![Level::default(); 9];
                node.children().filter(|n| is(n, "lvl")).filter_map(level).for_each(|(at, l)| levels[at] = l);
                kinds.insert(attr(node, "abstractNumId").unwrap_or_default(), levels);
            } else if is(&node, "num")
                && let (Some(id), Some(kind)) = (attr(node, "numId"), val(node, "abstractNumId"))
                && let Some(levels) = kinds.get(kind)
            {
                let mut list = List { kind: kind.to_owned(), levels: levels.clone(), again: [None; 9] };
                for own in node.children().filter(|n| is(n, "lvlOverride")) {
                    let Some(at) = attr(own, "ilvl").and_then(|l| l.parse::<usize>().ok()).filter(|l| *l < 9) else { continue };
                    if let Some((_, l)) = child(own, "lvl").and_then(level) {
                        list.levels[at] = l;
                    }
                    list.again[at] = val(own, "startOverride").and_then(|s| s.parse().ok());
                }
                lists.insert(id.to_owned(), list);
            }
        }
        self.lists = lists;
    }

    /// The signs of the lists, and how far in each level goes.
    fn list_css(&mut self) -> String {
        let lists = std::mem::take(&mut self.lists);
        let mut out = String::new();
        let mut ids: Vec<&String> = lists.keys().collect();
        ids.sort();
        for id in ids.into_iter().filter(|id| id.bytes().all(|b| b.is_ascii_digit())) {
            for (i, level) in lists[id].levels.iter().enumerate() {
                let (left, first) = (level.look.left.unwrap_or(0.0), level.look.first.unwrap_or(0.0));
                let hang = (-first).max(0.0);
                let after = match level.then.as_str() {
                    "nothing" => "margin-right:0".to_owned(),
                    "space" => "margin-right:.25em".into(),
                    _ if level.right => "margin-right:.5em".into(),
                    _ => format!("min-width:{}pt;padding-right:.2em", if hang > 0.0 { hang } else { 18.0 }),
                };
                let ink = self.ink_css(&level.ink);
                out.push_str(&format!(
                    ".l{id}_{i},.on.l{id}_{i}{{padding-left:calc({left}pt + var(--edge));text-indent:{first}pt}}.l{id}_{i}::before{{{after};{ink}}}\n"
                ));
            }
        }
        self.lists = lists;
        out
    }

    fn family(&mut self, font: &str) -> String {
        let name: String = font.chars().filter(|c| c.is_alphanumeric() || " -_.&+".contains(*c)).take(80).collect();
        let other = self.families.get(font).copied().unwrap_or(match name.to_lowercase() {
            n if n.contains("mono") || n.contains("courier") || n.contains("consol") => "Consolas,monospace",
            n if ["times", "serif", "roman", "garamond", "book", "minion"].iter().any(|s| n.contains(s)) && !n.contains("sans") => {
                "'Times New Roman',serif"
            }
            n if n.contains("arial") || n.contains("helvetica") || n.contains("liberation sans") => "Arial,sans-serif",
            _ => "Calibri,'Segoe UI',sans-serif",
        });
        let family = format!("'{name}',{other}");
        let at = self.asked.iter().position(|f| *f == family).unwrap_or_else(|| {
            self.asked.push(family.clone());
            self.asked.len() - 1
        });
        format!("font-family:{family};--f:var(--f{at})")
    }

    fn ink_css(&mut self, ink: &Ink) -> String {
        let mut out = vec![];
        if let Some(font) = &ink.font {
            out.push(self.family(font));
        }
        let mut say = |name: &str, value: Option<String>| out.extend(value.map(|v| format!("{name}:{v}")));
        say("font-size", ink.size.map(|s| format!("{s}pt")));
        say("font-weight", ink.bold.map(|b| if b { "bold" } else { "normal" }.into()));
        say("font-style", ink.italic.map(|b| if b { "italic" } else { "normal" }.into()));
        say("text-transform", ink.caps.map(|b| if b { "uppercase" } else { "none" }.into()));
        say("font-variant-caps", ink.small.map(|b| if b { "small-caps" } else { "normal" }.into()));
        say("display", ink.hidden.filter(|h| *h).map(|_| "none".into()));
        say("color", ink.color.clone());
        say("background-color", ink.back.as_ref().map(|b| if b == "none" { "transparent".into() } else { b.clone() }));
        say("letter-spacing", ink.space.map(|s| format!("{s}pt")));
        if ink.line.is_some() || ink.strike.is_some() {
            let under = ink.line.filter(|l| *l != "none");
            let strike = ink.strike == Some(true);
            say(
                "text-decoration-line",
                Some(
                    match (under, strike) {
                        (Some(_), true) => "underline line-through",
                        (Some(_), false) => "underline",
                        (None, true) => "line-through",
                        _ => "none",
                    }
                    .into(),
                ),
            );
            say("text-decoration-style", under.map(str::to_owned));
        }
        match ink.raised {
            Some("baseline") | None => say("vertical-align", ink.lift.filter(|l| *l != 0.0).map(|l| format!("{l}pt"))),
            Some(raised) => {
                say("vertical-align", Some(raised.into()));
                // As Word draws them; the line keeps its height.
                say("font-size", Some(ink.size.map_or(".65em".into(), |s| format!("{}pt", s * 0.65))));
                say("line-height", Some("0!important".into()));
            }
        }
        out.join(";")
    }

    fn class(&mut self, css: String) -> usize {
        let next = self.classes.len();
        *self.classes.entry(css).or_insert(next)
    }

    /// The class of a paragraph of the style `id` with `props`, and the list it is in.
    fn paragraph_class(&mut self, props: Option<Node>, id: &str) -> (usize, Option<(String, u8)>) {
        let (mut look, mut ink) = (self.look.clone(), self.ink.clone());
        if let Some((l, i)) = &self.table {
            look.over(l);
            ink.over(i);
        }
        for style in self.chain(id) {
            look.over(&style.look);
            ink.over(&style.ink);
        }
        let own = props.map(|p| self.read_look(p)).unwrap_or_default();
        // A list named by the paragraph itself comes before what its style says of the edges.
        if let Some((list, level)) = &own.list
            && let Some(list) = self.lists.get(list)
        {
            let of = &list.levels[usize::from(*level)].look;
            look.left = look.left.filter(|_| of.left.is_none());
            look.first = look.first.filter(|_| of.first.is_none());
        }
        look.over(&own);
        let list = look.list.clone().filter(|(id, _)| self.lists.contains_key(id));
        let mut css = self.ink_css(&ink);
        let mut say = |text: String| {
            css.push(';');
            css.push_str(&text);
        };
        if let Some(left) = look.left {
            say(format!("padding-left:{left}pt"));
        }
        if let Some(right) = look.right {
            say(format!("padding-right:{right}pt"));
        }
        if let Some(first) = look.first {
            say(format!("text-indent:{first}pt"));
        }
        if let Some(align) = look.align {
            say(format!("text-align:{align}"));
        }
        if let Some(rtl) = look.rtl {
            say(format!("direction:{}", if rtl { "rtl" } else { "ltr" }));
        }
        if let Some(line) = look.line.filter(|l| *l != 1.0) {
            say(format!("--m:{line}"));
        }
        match look.high {
            Some((true, high)) => say(format!("--least:{high}pt")),
            Some((false, high)) => say(format!("--exact:{high}pt")),
            None => {}
        }
        if let Some(back) = look.back.as_ref().filter(|b| *b != "none") {
            say(format!("background-color:{back}"));
            if rgb(back.trim_start_matches('#')).is_some_and(is_dark) {
                say("--auto:#fff".into());
                if ink.color.is_none() {
                    say("color:#fff".into());
                }
            }
        }
        for (asked, css) in [
            (look.keep_next, "break-after:avoid"),
            (look.keep_lines, "break-inside:avoid"),
            (look.new_page, "break-before:column"),
            (look.alone, "orphans:1;widows:1"),
        ] {
            if asked == Some(true) {
                say(css.into());
            }
        }
        let mut edged = false;
        for (side, edge) in ["top", "right", "bottom", "left"].iter().zip(&look.borders) {
            if let Some((border, space)) = edge.as_ref().filter(|(b, _)| b != "none") {
                edged = true;
                say(format!("border-{side}:{border}"));
                // The sides hang out, so the words stay in line with the others.
                match *side {
                    "left" => {
                        say(format!("margin-left:-{space}pt;--edge:{space}pt"));
                        // Else its list says it.
                        if look.left.is_some() || list.is_none() {
                            say(format!("padding-left:{}pt", space + look.left.unwrap_or(0.0)));
                        }
                    }
                    "right" => say(format!("margin-right:-{space}pt;padding-right:{}pt", space + look.right.unwrap_or(0.0))),
                    side => say(format!("padding-{side}:{space}pt")),
                }
            }
        }
        let known = json!({
            "before": look.before.unwrap_or(0.0), "after": look.after.unwrap_or(0.0), "tight": look.tight.unwrap_or(false),
            "tabs": look.tabs, "left": look.left, "edged": edged,
        });
        // What only the layout knows tells two classes apart too.
        let class = self.class(format!("{css}/*{}*/", known.to_string().replace("*/", "")));
        self.known.insert(class, known);
        (class, list)
    }

    // --------------------------------------------------------------------------------------------------------- the blocks

    /// Another part of the file: a header.
    fn aside(&mut self, name: &str) -> String {
        let Some(text) = self.zip.text(name) else { return String::new() };
        let Ok(xml) = super::xml(&text) else { return String::new() };
        let mut links = self.zip.links(name);
        self.apart(xml.root_element(), &mut links)
    }

    /// What is in `at`, of another part of the file, with the `links` of that part: not typed in.
    fn apart(&mut self, at: Node, links: &mut HashMap<String, (String, String)>) -> String {
        std::mem::swap(&mut self.links, links);
        let still = std::mem::replace(&mut self.still, true);
        let mut out = String::new();
        at.children().for_each(|n| self.block(n, &mut out));
        self.still = still;
        std::mem::swap(&mut self.links, links);
        out
    }

    fn mark(&self, node: Node) -> String {
        if self.still { String::new() } else { format!(" data-b=\"{}\"", node.range().start) }
    }

    fn block(&mut self, node: Node, out: &mut String) {
        match node.tag_name().name() {
            "p" => self.paragraph(node, out),
            "tbl" => self.table(node, out),
            // What is in a frame of a form or a table of contents: blocks of its own.
            "sdt" | "customXml" | "ins" | "moveTo" => {
                let inner = if is(&node, "sdt") { child(node, "sdtContent") } else { Some(node) };
                let Some(inner) = inner else { return };
                let own = if self.still { String::new() } else { format!(" data-c=\"{}\"", inner.range().start) };
                out.push_str(&format!("<div class=\"g\"{}><div{own}>", self.mark(node)));
                for n in inner.children() {
                    self.block(n, out);
                }
                out.push_str("</div></div>");
            }
            "sectPr" | "tcPr" | "sdtPr" | "customXmlPr" => {}
            "AlternateContent" => {
                if let Some(n) = child(node, "Fallback") {
                    let still = std::mem::replace(&mut self.still, true);
                    out.push_str(&format!(
                        "<div class=\"g\" contenteditable=\"false\"{}>",
                        if still { String::new() } else { format!(" data-b=\"{}\"", node.range().start) }
                    ));
                    n.children().for_each(|n| self.block(n, out));
                    out.push_str("</div>");
                    self.still = still;
                }
            }
            // Bookmarks and the like: nothing to see, and not to be lost.
            _ if node.is_element() && !self.still => out.push_str(&format!("<div hidden{}></div>", self.mark(node))),
            _ => {}
        }
    }

    fn paragraph(&mut self, p: Node, out: &mut String) {
        let props = child(p, "pPr");
        let style = props.and_then(|n| val(n, "pStyle")).filter(|s| self.styles.contains_key(*s)).map_or(self.usual.clone(), str::to_owned);
        let (class, list) = self.paragraph_class(props, &style);
        // A field over several paragraphs (a table of contents) is not to be cut in two: they go together, or not at all.
        let locked = !self.still && (self.open > 0 || !is_whole(p));
        if !self.still {
            if self.open == 0 {
                self.group = p.range().start;
            }
            self.open = (self.open + field_marks(p)).max(0);
        }
        let still = self.still;
        self.still |= locked;
        let mut words = String::new();
        self.words(p, &mut words);
        self.still = still;
        let mut classes = format!("c{class}");
        let mut more = String::new();
        if let Some((list, level)) = &list {
            classes.push_str(&format!(" l l{}_{level}", escape(list)));
            more.push_str(&format!(" data-n=\"{}:{level}\"", escape(list)));
        }
        if let Some(sect) = props.and_then(|n| child(n, "sectPr")).filter(|_| !still) {
            more.push_str(&format!(" data-end=\"{}\"", sect.range().start));
        }
        if locked {
            more.push_str(&format!(" contenteditable=\"false\" data-g=\"{}\"", self.group));
        }
        if !still {
            more.push_str(&format!(" data-b=\"{}\"", p.range().start));
        }
        out.push_str(&format!("<p class=\"{classes}\" data-s=\"{}\"{more}>{words}", escape(&style)));
        // An empty one has the height of its own letters.
        if !words.contains("<img") && !words.contains("data-page") && !has_text(&words) {
            match props.and_then(|n| child(n, "rPr")) {
                Some(mark) => {
                    let ink = self.read_ink(mark);
                    let css = self.ink_css(&Ink { hidden: None, ..ink });
                    let class = self.class(css);
                    out.push_str(&format!("<span class=\"c{class}\"{}><br></span>", self.from(mark)));
                }
                None => out.push_str("<br>"),
            }
        } else if words.ends_with("<br class=\"b\"></span>") {
            out.push_str("<br>"); // the empty line after it
        }
        out.push_str("</p>");
    }

    /// Where the looks of letters are in the file.
    fn from(&self, node: Node) -> String {
        if self.still { String::new() } else { format!(" data-r=\"{}\"", node.range().start) }
    }

    /// What is kept as it is: shown, not typed in.
    fn kept(&self, from: Node, to: Node) -> String {
        if self.still { String::new() } else { format!(" data-x=\"{}-{}\" contenteditable=\"false\"", from.range().start, to.range().end) }
    }

    fn words(&mut self, at: Node, out: &mut String) {
        let nodes: Vec<Node> = at.children().filter(Node::is_element).collect();
        let mut i = 0;
        while let Some(&node) = nodes.get(i) {
            if let Some(end) = field_end(&nodes[i..]) {
                self.field(&nodes[i..=i + end], out);
                i += end + 1;
                continue;
            }
            i += 1;
            match node.tag_name().name() {
                "r" => self.run(node, out),
                "hyperlink" => {
                    let to = attr(node, "id").and_then(|id| self.links.get(id)).map(|(_, to)| to.clone());
                    let to = to
                        .map(|to| format!(" data-to=\"{}\" title=\"{}&#10;Ctrl + click to open\"", escape(&to), escape(&to)))
                        .unwrap_or_default();
                    self.wrapped("a", node, &to, out);
                }
                "ins" | "moveTo" | "smartTag" | "customXml" | "dir" | "bdo" => self.wrapped("span", node, "", out),
                "sdt" => {
                    if let Some(inner) = child(node, "sdtContent") {
                        let own = if self.still { String::new() } else { format!(" data-w=\"{}\"", node.range().start) };
                        out.push_str(&format!("<span{own}>"));
                        self.words(inner, out);
                        out.push_str("</span>");
                    }
                }
                "fldSimple" => {
                    let code = attr(node, "instr").unwrap_or_default().to_owned();
                    self.shown_field(node, node, &code, &[node], out);
                }
                "oMath" | "oMathPara" => {
                    let kept = self.kept(node, node);
                    let display = if is(&node, "oMathPara") { " display=\"block\"" } else { "" };
                    out.push_str(&format!("<span class=\"f\"{kept}><math{display}><mrow>"));
                    math(node, out);
                    out.push_str("</mrow></math></span>");
                }
                "pPr" | "proofErr" | "smartTagPr" | "customXmlPr" => {}
                _ if !self.still => out.push_str(&format!("<span hidden{}></span>", self.kept(node, node))),
                _ => {}
            }
        }
    }

    fn wrapped(&mut self, tag: &str, node: Node, more: &str, out: &mut String) {
        let own = if self.still { String::new() } else { format!(" data-w=\"{}\"", node.range().start) };
        out.push_str(&format!("<{tag}{own}{more}>"));
        self.words(node, out);
        out.push_str(&format!("</{tag}>"));
    }

    /// A field from its first mark to its last: a page number, a reference, a date…
    fn field(&mut self, nodes: &[Node], out: &mut String) {
        let marks = |n: &Node, kind: &str| n.descendants().any(|f| is(&f, "fldChar") && attr(f, "fldCharType") == Some(kind));
        let code: String = nodes.iter().flat_map(|n| n.descendants()).filter(|n| is(n, "instrText")).filter_map(|n| n.text()).collect();
        let from = nodes.iter().position(|n| marks(n, "separate")).map_or(nodes.len(), |i| i + 1);
        self.shown_field(nodes[0], nodes[nodes.len() - 1], &code, &nodes[from..], out);
    }

    fn shown_field(&mut self, from: Node, to: Node, code: &str, shown: &[Node], out: &mut String) {
        let kept = self.kept(from, to);
        let still = std::mem::replace(&mut self.still, true);
        let kind = code.split_whitespace().next().unwrap_or_default().to_uppercase();
        let mut inner = String::new();
        for node in shown {
            if is(node, "r") { self.run(*node, &mut inner) } else { self.words(*node, &mut inner) }
        }
        self.still = still;
        let count = match kind.as_str() {
            "PAGE" => " data-count=\"page\"",
            "NUMPAGES" | "SECTIONPAGES" => " data-count=\"all\"",
            _ => "",
        };
        if !count.is_empty() && !inner.contains("<span") {
            let class = child(from, "rPr").map(|p| self.read_ink(p)).map(|ink| self.ink_css(&ink)).map(|css| self.class(css));
            inner = format!("<span class=\"c{}\">1</span>", class.unwrap_or(usize::MAX));
        }
        out.push_str(&format!("<span class=\"f\"{kept}{count}>{inner}</span>"));
    }

    fn run(&mut self, run: Node, out: &mut String) {
        let props = child(run, "rPr");
        let mut ink = Ink::default();
        if let Some(props) = props {
            for style in val(props, "rStyle").map(|s| self.chain(s)).unwrap_or_default() {
                ink.over(&style.ink);
            }
            ink.over(&self.read_ink(props));
        }
        let css = self.ink_css(&ink);
        let class = if css.is_empty() { String::new() } else { format!(" class=\"c{}\"", self.class(css)) };
        let mut inner = String::new();
        for node in run.children().filter(Node::is_element) {
            self.piece(node, &mut inner);
        }
        if !inner.is_empty() {
            out.push_str(&format!("<span{}{class}>{inner}</span>", self.from(run)));
        }
    }

    fn piece(&mut self, node: Node, out: &mut String) {
        let kept = self.kept(node, node);
        match node.tag_name().name() {
            "t" => out.push_str(&escape(node.text().unwrap_or_default()).replace('\n', " ")),
            "tab" => out.push_str("<span class=\"t\" contenteditable=\"false\">\t</span>"),
            "ptab" => {
                let to = match attr(node, "alignment") {
                    Some("right") => "right",
                    Some("center") => "center",
                    _ => "left",
                };
                out.push_str(&format!("<span class=\"t\" data-to=\"{to}\"{kept}>\t</span>"));
            }
            "br" | "cr" => match attr(node, "type") {
                Some("page") => out.push_str(&format!("<span data-page{kept}></span>")),
                Some("column") => out.push_str(&format!("<span{kept}></span>")),
                _ => out.push_str("<br class=\"b\">"),
            },
            "noBreakHyphen" => out.push('\u{2011}'),
            "softHyphen" => out.push('\u{AD}'),
            "sym" => out.push_str(&format!("<span class=\"f\"{kept}>{}</span>", symbol(node))),
            "footnoteReference" | "endnoteReference" => {
                let is_end = is(&node, "endnoteReference");
                self.notes.push((is_end, attr(node, "id").unwrap_or_default().to_owned()));
                let n = self.notes.iter().filter(|(end, _)| *end == is_end).count();
                let (kind, said) = if is_end { ("end", roman(n)) } else { ("foot", n.to_string()) };
                out.push_str(&format!("<span class=\"f\" data-note=\"{kind}{n}\"{kept}>{said}</span>"));
            }
            "footnoteRef" | "endnoteRef" => out.push_str("<span class=\"f\" data-ref></span>"),
            "drawing" => {
                for n in node.children().filter(|n| is(n, "inline") || is(n, "anchor")) {
                    self.drawing(n, &kept, out);
                }
            }
            "AlternateContent" => {
                let inner = child(node, "Choice").filter(|c| c.children().any(|n| is(&n, "drawing"))).or(child(node, "Fallback"));
                let still = std::mem::replace(&mut self.still, true);
                let mut html = String::new();
                inner.into_iter().flat_map(|n| n.children()).for_each(|n| self.piece(n, &mut html));
                self.still = still;
                out.push_str(&format!("<span class=\"f\"{kept}>{html}</span>"));
            }
            "pict" | "object" => self.old_drawing(node, &kept, out),
            "rPr" | "lastRenderedPageBreak" => {}
            _ if !self.still => out.push_str(&format!("<span hidden{kept}></span>")),
            _ => {}
        }
    }

    // ------------------------------------------------------------------------------------------------------- the drawings

    /// The address of a picture of the file; none for what a page cannot draw (drawings for a printer: WMF, EMF).
    fn picture(&mut self, id: &str) -> Option<String> {
        let (_, name) = self.links.get(id)?.clone();
        if let Some(at) = self.seen.get(&name) {
            return Some(format!("/m/{at}"));
        }
        let bytes = self.zip.get(&name)?;
        let kind = match image::guess_format(&bytes) {
            Ok(image::ImageFormat::Png) => "image/png",
            Ok(image::ImageFormat::Jpeg) => "image/jpeg",
            Ok(image::ImageFormat::Gif) => "image/gif",
            Ok(image::ImageFormat::Bmp) => "image/bmp",
            Ok(image::ImageFormat::WebP) => "image/webp",
            _ if name.to_lowercase().ends_with(".svg") => "image/svg+xml",
            _ => return None,
        };
        self.pictures.push((kind, bytes.into()));
        self.seen.insert(name, self.pictures.len() - 1);
        Some(format!("/m/{}", self.pictures.len() - 1))
    }

    fn color(&self, node: Node) -> Option<String> {
        let c = node.children().find(|n| is(n, "srgbClr") || is(n, "schemeClr") || is(n, "sysClr") || is(n, "prstClr"))?;
        let mut color = match c.tag_name().name() {
            "srgbClr" => rgb(attr(c, "val")?)?,
            "sysClr" => rgb(attr(c, "lastClr")?)?,
            "prstClr" => return attr(c, "val").filter(|v| v.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_owned),
            _ => {
                let name = match attr(c, "val")? {
                    "bg1" => "lt1",
                    "tx1" => "dk1",
                    "bg2" => "lt2",
                    "tx2" => "dk2",
                    name => name,
                };
                *self.theme.get(name)?
            }
        };
        let mut seen = 1.0;
        for change in c.children() {
            let k = attr(change, "val").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 100_000.0;
            match change.tag_name().name() {
                "lumMod" | "shade" => color = toned(color, k.min(1.0) - 1.0),
                "lumOff" => color = toned(color, k),
                "tint" => color = toned(color, 1.0 - k),
                "alpha" => seen = k,
                _ => {}
            }
        }
        Some(if seen < 1.0 { format!("rgb({} {} {} / {seen:.2})", color[0], color[1], color[2]) } else { css_color(color) })
    }

    fn drawing(&mut self, node: Node, kept: &str, out: &mut String) {
        let size = child(node, "extent");
        let [w, h] = ["cx", "cy"].map(|n| size.and_then(|s| emu(s, n)).unwrap_or(100.0).max(0.0));
        let still = std::mem::replace(&mut self.still, true);
        let mut inner = String::new();
        if let Some(data) = child(node, "graphic").and_then(|g| child(g, "graphicData")) {
            for n in data.children().filter(Node::is_element) {
                self.graphic(n, &mut inner);
            }
        }
        self.still = still;
        if is(&node, "inline") {
            out.push_str(&format!("<span class=\"d\"{kept} style=\"width:{w}pt;height:{h}pt\">{inner}</span>"));
            return;
        }
        let spot = |name: &str| {
            let n = child(node, name);
            let from = n.and_then(|n| attr(n, "relativeFrom")).unwrap_or("column").to_owned();
            let text = |what: &str| n.and_then(|n| child(n, what)).and_then(|n| n.text()).map(|t| t.trim().to_owned());
            let by = text("posOffset").and_then(|t| t.parse::<f64>().ok()).map(|v| (v / 12700.0) as f32);
            (from, by, text("align").unwrap_or_default())
        };
        let ((from_x, x, side), (from_y, y, _)) = (spot("positionH"), spot("positionV"));
        let gap = |name: &str| emu(node, name).unwrap_or(0.0);
        let wraps = ["wrapSquare", "wrapTight", "wrapThrough"].iter().any(|n| child(node, n).is_some());
        if child(node, "wrapTopAndBottom").is_some() {
            let align = if side == "center" {
                "margin-left:auto;margin-right:auto".into()
            } else {
                format!("margin-left:{}pt", x.unwrap_or(0.0).max(0.0))
            };
            let top = gap("distT") + y.filter(|_| from_y == "paragraph").unwrap_or(0.0).max(0.0);
            out.push_str(&format!(
                "<span class=\"d\"{kept} style=\"display:block;width:{w}pt;height:{h}pt;margin-top:{top}pt;margin-bottom:{}pt;{align}\">{inner}</span>",
                gap("distB")
            ));
        } else if wraps && from_y != "page" {
            // The words go beside: on its left when it is on the right.
            let right = side == "right" || side == "outside" || x.is_some_and(|x| x > 230.0);
            let top = if from_y == "paragraph" || from_y == "line" { y.unwrap_or(0.0).max(0.0) } else { 0.0 };
            out.push_str(&format!(
                "<span class=\"d\"{kept} style=\"float:{};width:{w}pt;height:{h}pt;margin:{top}pt {}pt {}pt {}pt\">{inner}</span>",
                if right { "right" } else { "left" },
                if right { 0.0 } else { gap("distR") },
                gap("distB"),
                if right { gap("distL") } else { x.filter(|_| from_x != "page").unwrap_or(0.0).max(0.0) },
            ));
        } else {
            // Over or under the words: page.js puts it, once it knows the page.
            let under = if attr(node, "behindDoc") == Some("1") { " under" } else { "" };
            let align = |name: &str| spot(name).2;
            out.push_str(&format!(
                "<span class=\"o\"{kept}><span class=\"d{under}\" data-at=\"{}|{}|{}|{}|{}|{}\" style=\"width:{w}pt;height:{h}pt\">{inner}</span></span>",
                escape(&from_x),
                x.map(|x| x.to_string()).unwrap_or_default(),
                escape(&side),
                escape(&from_y),
                y.map(|y| y.to_string()).unwrap_or_default(),
                escape(&align("positionV")),
            ));
        }
    }

    /// A picture, a shape with its words, or several of them; it fills the room around it.
    fn graphic(&mut self, node: Node, out: &mut String) {
        self.depth += 1;
        if self.depth < 12 {
            self.graphic_in(node, out);
        }
        self.depth -= 1;
    }

    fn graphic_in(&mut self, node: Node, out: &mut String) {
        let turned = |x: Option<Node>| {
            let Some(x) = x else { return String::new() };
            let turn = attr(x, "rot").and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.0) / 60_000.0;
            let flip = |n: &str| if attr(x, n) == Some("1") { -1 } else { 1 };
            if turn == 0.0 && flip("flipH") + flip("flipV") == 2 {
                return String::new();
            }
            format!("transform:rotate({turn}deg) scale({},{});", flip("flipH"), flip("flipV"))
        };
        match node.tag_name().name() {
            "pic" => {
                let fill = child(node, "blipFill");
                let id = fill.and_then(|f| child(f, "blip")).and_then(|b| attr(b, "embed")).unwrap_or_default().to_owned();
                let Some(from) = self.picture(&id) else { return other("A picture for a printer", out) };
                let cut = fill.and_then(|f| child(f, "srcRect")).map(|r| {
                    let side = |n: &str| attr(r, n).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0).clamp(0.0, 99_000.0) / 1000.0;
                    format!("object-view-box:inset({}% {}% {}% {}%);", side("t"), side("r"), side("b"), side("l"))
                });
                let turn = turned(child(node, "spPr").and_then(|s| child(s, "xfrm")));
                out.push_str(&format!("<img src=\"{from}\" alt=\"\" draggable=\"false\" style=\"{}{turn}\">", cut.unwrap_or_default()));
            }
            "wsp" => {
                let props = child(node, "spPr");
                let style = child(node, "style");
                let themed =
                    |name: &str| style.and_then(|s| child(s, name)).filter(|n| attr(*n, "idx") != Some("0")).and_then(|n| self.color(n));
                let none = |n: Option<Node>| n.is_some_and(|n| child(n, "noFill").is_some());
                let solid = |n: Option<Node>| n.and_then(|n| child(n, "solidFill")).and_then(|f| self.color(f));
                let line = props.and_then(|p| child(p, "ln"));
                let mut css = turned(props.and_then(|p| child(p, "xfrm")));
                let shape = props.and_then(|p| child(p, "prstGeom")).and_then(|g| attr(g, "prst")).unwrap_or("rect");
                let fill = if none(props) { None } else { solid(props).or(themed("fillRef")) };
                let edge = if none(line) { None } else { solid(line).or(themed("lnRef")) };
                let wide = line.and_then(|l| emu(l, "w")).unwrap_or(0.75).max(0.25);
                if shape.contains("ine") && !shape.contains("inear") || shape.contains("onnector") {
                    if let Some(edge) = edge {
                        css.push_str(&format!("border-top:{wide}pt solid {edge};"));
                    }
                } else {
                    if fill.as_deref().and_then(|f| rgb(f.trim_start_matches('#'))).is_some_and(is_dark) {
                        css.push_str("--auto:#fff;color:#fff;");
                    }
                    css.extend(fill.map(|f| format!("background:{f};")));
                    css.extend(edge.map(|e| format!("border:{wide}pt solid {e};")));
                    match shape {
                        "ellipse" => css.push_str("border-radius:50%;"),
                        s if s.starts_with("round") || s == "flowChartAlternateProcess" => css.push_str("border-radius:8pt;"),
                        _ => {}
                    }
                }
                let body = child(node, "bodyPr");
                let edge = |n: &str, or: f32| body.and_then(|b| emu(b, n)).unwrap_or(or);
                css.push_str(&format!(
                    "padding:{}pt {}pt {}pt {}pt;justify-content:{};",
                    edge("tIns", 3.6),
                    edge("rIns", 7.2),
                    edge("bIns", 3.6),
                    edge("lIns", 7.2),
                    match body.and_then(|b| attr(b, "anchor")) {
                        Some("ctr") => "center",
                        Some("b") => "flex-end",
                        _ => "flex-start",
                    }
                ));
                css.extend(style.and_then(|s| child(s, "fontRef")).and_then(|f| self.color(f)).map(|c| format!("--auto:{c};color:{c};")));
                out.push_str(&format!("<span class=\"s\" style=\"{css}\">"));
                self.boxed(node, out);
                out.push_str("</span>");
            }
            "wgp" | "grpSp" => {
                let x = child(node, "grpSpPr").and_then(|p| child(p, "xfrm"));
                let pair = |name: &str, a: &str, b: &str| {
                    let n = x.and_then(|x| child(x, name))?;
                    Some((emu(n, a)?, emu(n, b)?))
                };
                let (from, size) = (pair("chOff", "x", "y").unwrap_or_default(), pair("chExt", "cx", "cy").unwrap_or((1.0, 1.0)));
                for n in node.children().filter(|n| ["pic", "wsp", "grpSp", "wgp"].contains(&n.tag_name().name())) {
                    let own = child(n, "spPr").or(child(n, "grpSpPr")).and_then(|p| child(p, "xfrm"));
                    let of = |name: &str, a: &str| own.and_then(|x| child(x, name)).and_then(|n| emu(n, a)).unwrap_or(0.0);
                    let part = |v: f32, whole: f32| if whole > 0.0 { v / whole * 100.0 } else { 0.0 };
                    out.push_str(&format!(
                        "<span class=\"i\" style=\"left:{}%;top:{}%;width:{}%;height:{}%\">",
                        part(of("off", "x") - from.0, size.0),
                        part(of("off", "y") - from.1, size.1),
                        part(of("ext", "cx"), size.0),
                        part(of("ext", "cy"), size.1)
                    ));
                    self.graphic(n, out);
                    out.push_str("</span>");
                }
            }
            "chart" => other("Chart", out),
            _ => other("Drawing", out),
        }
    }

    /// The words of a shape.
    fn boxed(&mut self, node: Node, out: &mut String) {
        // With the looks of the text around the drawing, not of the table it may be in.
        let table = self.table.take();
        let mut inner = String::new();
        if let Some(words) = node.descendants().find(|n| is(n, "txbxContent")) {
            words.children().for_each(|n| self.block(n, &mut inner));
        }
        // HTML has no paragraph in a paragraph: page.js puts them there.
        out.push_str(&format!("<span class=\"w\" data-html=\"{}\"></span>", escape(&inner)));
        self.table = table;
    }

    /// A drawing as Word wrote them before 2010.
    fn old_drawing(&mut self, node: Node, kept: &str, out: &mut String) {
        let Some(shape) = node.descendants().find(|n| is(n, "imagedata") || is(n, "txbxContent")) else {
            return out.push_str(&format!("<span hidden{kept}></span>"));
        };
        let style = shape.ancestors().find_map(|a| attr(a, "style")).unwrap_or_default();
        let size = |name: &str| {
            let v = style.split(';').find_map(|s| s.trim().strip_prefix(name)?.trim().strip_prefix(':'))?.trim();
            points(v).filter(|_| !v.ends_with(|c: char| c.is_ascii_digit())).or(v.strip_suffix("px")?.parse::<f32>().ok().map(|v| v * 0.75))
        };
        let still = std::mem::replace(&mut self.still, true);
        let mut inner = String::new();
        let mut css = String::new();
        if is(&shape, "imagedata") {
            match attr(shape, "id").and_then(|id| self.picture(id)) {
                Some(from) => inner = format!("<img src=\"{from}\" alt=\"\" draggable=\"false\">"),
                None => other("A picture for a printer", &mut inner),
            }
        } else {
            css = "border:.75pt solid #000;padding:3.6pt 7.2pt;".into();
            self.boxed(node, &mut inner);
        }
        self.still = still;
        let side = |n: &str| size(n).map(|v| format!("{n}:{v}pt;")).unwrap_or_default();
        out.push_str(&format!("<span class=\"d\"{kept} style=\"{}{}{css}\">{inner}</span>", side("width"), side("height")));
    }

    // --------------------------------------------------------------------------------------------------------- the tables

    fn table(&mut self, table: Node, out: &mut String) {
        self.depth += 1;
        if self.depth < 12 {
            self.table_in(table, out);
        }
        self.depth -= 1;
    }

    fn table_in(&mut self, table: Node, out: &mut String) {
        let props = child(table, "tblPr");
        let mut look = TableLook::default();
        for style in props.and_then(|p| val(p, "tblStyle")).map(|s| self.chain(s)).unwrap_or_default() {
            look.over(&style.table);
        }
        look.over(&self.read_table_look(table));
        let parts = std::mem::take(&mut look.parts);
        // Which of the style's parts this table wears.
        let wears = props.and_then(|p| child(p, "tblLook"));
        let bits = wears.and_then(|w| u32::from_str_radix(attr(w, "val")?, 16).ok()).unwrap_or(0x04A0);
        let worn = |name: &str, bit: u32| wears.and_then(|w| attr(w, name)).map_or(bits & bit != 0, |v| v == "1" || v == "true");
        let (first_row, last_row) = (worn("firstRow", 0x20), worn("lastRow", 0x40));
        let (first_column, last_column) = (worn("firstColumn", 0x80), worn("lastColumn", 0x100));
        let (rows_band, columns_band) = (!worn("noHBand", 0x200), !worn("noVBand", 0x400));

        struct Tile<'a, 'i> {
            node: Node<'a, 'i>,
            at: usize,
            wide: usize,
            /// Starts a cell over several rows, or goes on with one.
            merge: Option<bool>,
            look: TableLook,
        }
        let mine = |n: &Node, name: &str, up: Node| {
            is(n, name) && n.ancestors().skip(1).find(|a| a.tag_name().name() == up.tag_name().name()) == Some(up)
        };
        let mut rows: Vec<(Node, Vec<Tile>)> = vec![];
        for row in table.descendants().filter(|n| mine(n, "tr", table)) {
            let own = child(row, "trPr");
            let mut at = own.and_then(|p| val(p, "gridBefore")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(63);
            let mut tiles = vec![];
            for node in row.descendants().filter(|n| mine(n, "tc", row)) {
                let props = child(node, "tcPr");
                let wide = props.and_then(|p| val(p, "gridSpan")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 63);
                let merge = props.and_then(|p| child(p, "vMerge")).map(|m| attr(m, "val") == Some("restart"));
                tiles.push(Tile { node, at, wide, merge, look: TableLook::default() });
                at += wide;
            }
            rows.push((row, tiles));
        }
        let columns = rows.iter().flat_map(|(_, t)| t.last()).map(|t| t.at + t.wide).max().unwrap_or(0).min(200);
        if columns == 0 {
            return out.push_str(&format!("<div hidden{}></div>", self.mark(table)));
        }
        let grid = child(table, "tblGrid").into_iter().flat_map(|g| g.children()).filter(|n| is(n, "gridCol"));
        let mut widths: Vec<f32> = grid.map(|n| length(n, "w").unwrap_or(0.0).max(0.0)).collect();
        widths.resize(columns, 0.0);
        // Without its columns' widths, those of its cells.
        for t in rows.iter().flat_map(|(_, t)| t).filter(|t| t.wide == 1) {
            if widths[t.at.min(columns - 1)] <= 0.0 {
                let own = child(t.node, "tcPr").and_then(|p| child(p, "tcW")).filter(|w| attr(*w, "type") != Some("pct"));
                widths[t.at.min(columns - 1)] = own.and_then(|w| length(w, "w")).unwrap_or(0.0);
            }
        }
        let known = widths.iter().filter(|w| **w > 0.0).count();
        let usual = if known > 0 { widths.iter().sum::<f32>() / known as f32 } else { 450.0 / columns as f32 };
        widths.iter_mut().filter(|w| **w <= 0.0).for_each(|w| *w = usual);

        let count = rows.len();
        for (r, (_, tiles)) in rows.iter_mut().enumerate() {
            for t in tiles {
                let mut own = TableLook { borders: Default::default(), ..look.clone() };
                let band = r.saturating_sub(usize::from(first_row));
                let column = t.at.saturating_sub(usize::from(first_column));
                let wear = [
                    (columns_band, if column % 2 == 0 { "band1Vert" } else { "band2Vert" }),
                    (rows_band, if band % 2 == 0 { "band1Horz" } else { "band2Horz" }),
                    (first_column && t.at == 0, "firstCol"),
                    (last_column && t.at + t.wide >= columns, "lastCol"),
                    (first_row && r == 0, "firstRow"),
                    (last_row && r + 1 == count, "lastRow"),
                ];
                for (_, name) in wear.iter().filter(|(on, _)| *on) {
                    if let Some(part) = parts.get(*name) {
                        let mut part = part.clone();
                        // The lines inside a part are those between its cells.
                        let [_, right, _, left, between_rows, between_columns] = &mut part.borders;
                        if *name != "firstCol" && *name != "lastCol" {
                            let inside = between_columns.take();
                            if inside.is_some() {
                                (*left, *right) = (
                                    if t.at > 0 { inside.clone() } else { left.take() },
                                    if t.at + t.wide < columns { inside } else { right.take() },
                                );
                            } else {
                                *left = left.take().filter(|_| t.at == 0);
                                *right = right.take().filter(|_| t.at + t.wide >= columns);
                            }
                        }
                        *between_rows = None;
                        own.over(&part);
                    }
                }
                own.over(&self.read_table_look(t.node));
                t.look = own;
            }
        }
        let edge = |r: usize, last: usize, t: &Tile, side: usize| -> Border {
            let table = match side {
                0 => {
                    if r == 0 {
                        0
                    } else {
                        4
                    }
                }
                1 => {
                    if t.at + t.wide >= columns {
                        1
                    } else {
                        5
                    }
                }
                2 => {
                    if last + 1 == count {
                        2
                    } else {
                        4
                    }
                }
                _ => {
                    if t.at == 0 {
                        3
                    } else {
                        5
                    }
                }
            };
            t.look.borders[side].clone().or(look.borders[table].clone()).unwrap_or("none".into())
        };

        let mut css = format!("width:{}pt;", widths.iter().sum::<f32>());
        match props.and_then(|p| val(p, "jc")) {
            Some("center") => css.push_str("margin-left:auto;margin-right:auto;"),
            Some("right" | "end") => css.push_str("margin-left:auto;"),
            _ => {
                let by = props.and_then(|p| child(p, "tblInd")).and_then(|n| length(n, "w")).unwrap_or(0.0);
                let by = if self.is_old { by - look.margins[3].unwrap_or(5.4) } else { by };
                css.push_str(&format!("margin-left:{by}pt;"));
            }
        }
        out.push_str(&format!("<table{} style=\"{css}\"><colgroup>", self.mark(table)));
        out.extend(widths.iter().map(|w| format!("<col style=\"width:{w}pt\">")));
        out.push_str("</colgroup>");
        let around = self.table.take();
        let is_head = |r: usize| child(rows[r].0, "trPr").is_some_and(|p| on(p, "tblHeader") == Some(true));
        // The first rows that say so come again at the top of each page.
        let heads = (0..count).take_while(|r| is_head(*r)).count();
        for (r, (row, tiles)) in rows.iter().enumerate() {
            if r == 0 && heads > 0 {
                out.push_str("<thead>");
            } else if r == heads {
                out.push_str("<tbody>");
            }
            let own = child(*row, "trPr");
            let high = own.and_then(|p| child(p, "trHeight")).and_then(|n| length(n, "val")).unwrap_or(0.0);
            let mark = if self.still { String::new() } else { format!(" data-t=\"{}\"", row.range().start) };
            let mut css = if high > 0.0 { format!("height:{high}pt;") } else { String::new() };
            if own.is_some_and(|p| on(p, "cantSplit") == Some(true)) {
                css.push_str("break-inside:avoid");
            }
            out.push_str(&format!("<tr{mark} style=\"{css}\">"));
            if let Some(first) = tiles.first().filter(|t| t.at > 0) {
                out.push_str(&format!("<td colspan=\"{}\"></td>", first.at));
            }
            for t in tiles {
                let starts = |(_, l): &(Node, Vec<Tile>)| l.iter().any(|o| o.at == t.at && o.merge == Some(true));
                if t.merge == Some(false) && rows[..r].iter().any(starts) {
                    continue;
                }
                let goes_on = |(_, l): &&(Node, Vec<Tile>)| l.iter().any(|o| o.at == t.at && o.merge == Some(false));
                let under = if t.merge == Some(true) { rows[r + 1..].iter().take_while(goes_on).count() } else { 0 };
                let m = |i: usize, or: f32| t.look.margins[i].unwrap_or(or);
                let mut css = format!("padding:{}pt {}pt {}pt {}pt", m(0, 0.0), m(1, 5.4), m(2, 0.0), m(3, 5.4));
                for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    css.push_str(&format!(";border-{side}:{}", edge(r, r + under, t, i)));
                }
                if let Some(back) = t.look.back.as_ref().filter(|b| *b != "none") {
                    css.push_str(&format!(";background-color:{back}"));
                    if rgb(back.trim_start_matches('#')).is_some_and(is_dark) {
                        css.push_str(";--auto:#fff;color:#fff");
                    }
                }
                css.extend(t.look.middle.map(|m| format!(";vertical-align:{m}")));
                let class = self.class(css);
                let own = if self.still { String::new() } else { format!(" data-c=\"{}\"", t.node.range().start) };
                let spans = |name: &str, n: usize| if n > 1 { format!(" {name}=\"{n}\"") } else { String::new() };
                out.push_str(&format!("<td class=\"c{class}\"{own}{}{}>", spans("colspan", t.wide), spans("rowspan", under + 1)));
                self.table = Some((t.look.look.clone(), t.look.ink.clone()));
                for n in t.node.children() {
                    self.block(n, out);
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
        self.table = around;
        out.push_str("</table>");
    }
}

/// What Pier does not draw, in its place.
fn other(name: &str, out: &mut String) {
    out.push_str(&format!("<span class=\"x\">{name}</span>"));
}

fn has_text(html: &str) -> bool {
    let mut inside = false;
    html.contains("class=\"d")
        || html.contains("<br")
        || html.chars().any(|c| {
            inside = (inside || c == '<') && c != '>';
            !inside && c != '>'
        })
}

pub(super) fn roman(mut n: usize) -> String {
    let signs = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    n = n.min(5000);
    for (value, sign) in signs {
        while n >= value {
            n -= value;
            out.push_str(sign);
        }
    }
    out
}

/// How many fields start (+) and end (−) in `node`.
fn field_marks(node: Node) -> i32 {
    node.descendants()
        .filter(|n| is(n, "fldChar"))
        .map(|n| match attr(n, "fldCharType") {
            Some("begin") => 1,
            Some("end") => -1,
            _ => 0,
        })
        .sum()
}

/// Whether each field of the file has its start, then its end.
fn fields_are_whole(root: Node) -> bool {
    let mut open = 0;
    let kinds = root.descendants().filter(|n| is(n, "fldChar")).filter_map(|n| attr(n, "fldCharType"));
    kinds.fold(true, |whole, kind| {
        let is_in = open > 0;
        open += i32::from(kind == "begin") - i32::from(kind == "end");
        whole && (is_in || kind == "begin")
    }) && open == 0
}

/// Where the field that starts with the first of `nodes` ends.
fn field_end(nodes: &[Node]) -> Option<usize> {
    let starts = |n: &Node| is(n, "r") && n.children().any(|f| is(&f, "fldChar") && attr(f, "fldCharType") == Some("begin"));
    nodes.first().filter(|n| starts(n))?;
    let mut open = 0;
    nodes.iter().position(|n| {
        open += field_marks(*n);
        open <= 0
    })
}

/// Whether every field that starts in `node` ends beside its start.
fn is_whole(node: Node) -> bool {
    let nodes: Vec<Node> = node.children().filter(Node::is_element).collect();
    let mut i = 0;
    while i < nodes.len() {
        if let Some(end) = field_end(&nodes[i..]) {
            i += end + 1;
        } else if is(&nodes[i], "r") && nodes[i].descendants().any(|n| is(&n, "fldChar")) || !is_whole(nodes[i]) {
            return false;
        } else {
            i += 1;
        }
    }
    true
}

/// An equation as MathML.
fn math(at: Node, out: &mut String) {
    let row = |node: Option<Node>| {
        let mut inner = String::from("<mrow>");
        if let Some(node) = node {
            math(node, &mut inner);
        }
        inner + "</mrow>"
    };
    for node in at.children().filter(Node::is_element) {
        let part = |name: &str| row(child(node, name));
        let sign = |name: &str| node.children().find(|n| n.tag_name().name().ends_with("Pr")).and_then(|p| val(p, name)).map(escape);
        match node.tag_name().name() {
            "r" => {
                let text: String = node.children().filter(|n| is(n, "t")).filter_map(|n| n.text()).collect();
                let mut word = String::new();
                let flush = |word: &mut String, out: &mut String| {
                    if !word.is_empty() {
                        let tag = if word.starts_with(|c: char| c.is_ascii_digit()) { "mn" } else { "mi" };
                        out.push_str(&format!("<{tag}>{}</{tag}>", escape(word)));
                        word.clear();
                    }
                };
                for c in text.chars() {
                    let digit = c.is_ascii_digit() || c == '.' && !word.is_empty();
                    if c.is_alphanumeric() || digit {
                        if !(digit && word.starts_with(|c: char| c.is_ascii_digit())) {
                            flush(&mut word, out);
                        }
                        word.push(c);
                    } else {
                        flush(&mut word, out);
                        if !c.is_whitespace() {
                            out.push_str(&format!("<mo>{}</mo>", escape(&c.to_string())));
                        }
                    }
                }
                flush(&mut word, out);
            }
            "f" => out.push_str(&format!("<mfrac>{}{}</mfrac>", part("num"), part("den"))),
            "sSup" => out.push_str(&format!("<msup>{}{}</msup>", part("e"), part("sup"))),
            "sSub" => out.push_str(&format!("<msub>{}{}</msub>", part("e"), part("sub"))),
            "sSubSup" => out.push_str(&format!("<msubsup>{}{}{}</msubsup>", part("e"), part("sub"), part("sup"))),
            "rad" => {
                let degree = child(node, "deg").filter(|d| d.descendants().any(|n| is(&n, "t")));
                match degree {
                    Some(degree) => out.push_str(&format!("<mroot>{}{}</mroot>", part("e"), row(Some(degree)))),
                    None => out.push_str(&format!("<msqrt>{}</msqrt>", part("e"))),
                }
            }
            "nary" => out.push_str(&format!(
                "<munderover><mo>{}</mo>{}{}</munderover>{}",
                sign("chr").unwrap_or("∫".into()),
                part("sub"),
                part("sup"),
                part("e")
            )),
            "d" => {
                let (start, end) = (sign("begChr").unwrap_or("(".into()), sign("endChr").unwrap_or(")".into()));
                let inner: Vec<String> = node.children().filter(|n| is(n, "e")).map(|n| row(Some(n))).collect();
                let between = format!("<mo>{}</mo>", sign("sepChr").unwrap_or("|".into()));
                out.push_str(&format!("<mrow><mo>{start}</mo>{}<mo>{end}</mo></mrow>", inner.join(&between)));
            }
            "func" => out.push_str(&format!("{}<mo>&#x2061;</mo>{}", part("fName"), part("e"))),
            "acc" => out.push_str(&format!("<mover accent=\"true\">{}<mo>{}</mo></mover>", part("e"), sign("chr").unwrap_or("^".into()))),
            "bar" => out.push_str(&format!("<mover>{}<mo>‾</mo></mover>", part("e"))),
            "limLow" => out.push_str(&format!("<munder>{}{}</munder>", part("e"), part("lim"))),
            "limUpp" => out.push_str(&format!("<mover>{}{}</mover>", part("e"), part("lim"))),
            "m" | "eqArr" => {
                let cell = |n: Node| format!("<mtd>{}</mtd>", row(Some(n)));
                let rows: String = if is(&node, "m") {
                    let one = |r: Node| r.children().filter(|n| is(n, "e")).map(cell).collect::<String>();
                    node.children().filter(|n| is(n, "mr")).map(|r| format!("<mtr>{}</mtr>", one(r))).collect()
                } else {
                    node.children().filter(|n| is(n, "e")).map(|n| format!("<mtr>{}</mtr>", cell(n))).collect()
                };
                out.push_str(&format!("<mtable>{rows}</mtable>"));
            }
            name if name.ends_with("Pr") => {}
            _ => math(node, out),
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------- saving

/// The looks of letters and of paragraphs, in the order Word wants them.
const LETTERS: &str = " rStyle rFonts b bCs i iCs caps smallCaps strike dstrike outline shadow emboss imprint noProof snapToGrid vanish webHidden color spacing w kern position sz szCs highlight u effect bdr shd fitText vertAlign rtl cs em lang eastAsianLayout specVanish oMath ";
const PARAGRAPH: &str = " pStyle keepNext keepLines pageBreakBefore framePr widowControl numPr suppressLineNumbers pBdr shd tabs suppressAutoHyphens kinsoku wordWrap overflowPunct topLinePunct autoSpaceDE autoSpaceDN bidi adjustRightInd snapToGrid spacing ind contextualSpacing mirrorIndents suppressOverlap jc textDirection textAlignment textboxTightWrap outlineLvl divId cnfStyle rPr sectPr pPrChange ";

struct Saver<'a, 'i> {
    text: &'a str,
    /// What starts where.
    at: HashMap<usize, Node<'a, 'i>>,
    /// The new blocks of each place that holds some.
    new: serde_json::Map<String, Value>,
    /// The names' prefix, `w:` nearly always.
    w: String,
    /// The paragraphs already written: another one made from the same has no name of its own.
    done: std::cell::RefCell<std::collections::HashSet<usize>>,
    /// The controls within a line whose words changed.
    filled: std::cell::RefCell<std::collections::HashSet<usize>>,
    /// An edit names what is not in the file.
    lost: std::cell::Cell<bool>,
}

/// The file `bytes` with the `edits` page.js tells: for each place that holds blocks, those in it now, one that did not
/// change by its number alone.
pub fn save(bytes: &[u8], edits: &str) -> Result<Vec<u8>, String> {
    super::roomy(|| save_in(bytes, edits))
}

fn save_in(bytes: &[u8], edits: &str) -> Result<Vec<u8>, String> {
    let new: serde_json::Map<String, Value> = serde_json::from_str(edits).map_err(|e| format!("The edits could not be read: {e}"))?;
    if new.is_empty() {
        return Ok(bytes.to_vec());
    }
    let zip = Zip::new(bytes.to_vec())?;
    let main = main(&zip);
    let text = zip.text(&main).ok_or("This is not a Word file.")?;
    let xml = super::xml(&text)?;
    let root = xml.root_element();
    // As written before the name: `w:`, or nothing.
    let w = text[root.range().start + 1..].split_once(is_name_end).map_or("", |(name, _)| name);
    let w = w.strip_suffix("document").unwrap_or("w:").to_owned();
    let at = root.descendants().filter(Node::is_element).map(|n| (n.range().start, n)).rev().collect();
    let saver = Saver { text: &text, at, new, w, done: Default::default(), filled: Default::default(), lost: Default::default() };
    let mut out = text[..root.range().start].to_owned();
    saver.copy(root, &mut out);
    out.push_str(&text[root.range().end..]);
    if saver.lost.get() || saver.new.keys().any(|k| k.parse().is_ok_and(|k: usize| !saver.at.contains_key(&k))) {
        return Err("What was typed is for the file as it was before: nothing is saved.".into());
    }
    let check = super::xml(&out).map_err(|_| "What was typed could not be written: nothing is saved.".to_owned())?;
    // A table of contents cut in two: Word would refuse the file.
    if fields_are_whole(root) && !fields_are_whole(check.root_element()) {
        return Err("Part of a table of contents was deleted. Undo that, or delete all of it".into());
    }
    Ok(zip.with(&[(&main, Some(out.into_bytes()))]))
}

fn is_name_end(c: char) -> bool {
    c.is_whitespace() || c == '>' || c == '/'
}

impl Saver<'_, '_> {
    fn raw(&self, node: Node) -> &str {
        &self.text[node.range()]
    }

    /// `node` as it was, but for what changed inside.
    fn copy(&self, node: Node, out: &mut String) {
        let start = node.range().start;
        if let Some(Value::Array(blocks)) = self.new.get(&start.to_string()) {
            return self.place(node, blocks, out);
        }
        if let Some(sdt) = node.parent().filter(|p| is(&node, "sdtPr") && self.is_filled(*p)) {
            return out.push_str(&self.control(sdt, node.range()));
        }
        // Nothing changed below: in one piece.
        let range = node.range();
        if !self.new.keys().any(|k| k.parse::<usize>().is_ok_and(|k| range.contains(&k))) {
            return out.push_str(self.raw(node));
        }
        let mut from = start;
        for child in node.children().filter(Node::is_element) {
            out.push_str(&self.text[from..child.range().start]);
            self.copy(child, out);
            from = child.range().end;
        }
        out.push_str(&self.text[from..range.end]);
    }

    /// Whether the words in the control `sdt` changed.
    fn is_filled(&self, sdt: Node) -> bool {
        let inside = child(sdt, "sdtContent").map(|n| n.range()).unwrap_or_default();
        self.filled.borrow().contains(&sdt.range().start) || self.new.keys().any(|k| k.parse::<usize>().is_ok_and(|k| inside.contains(&k)))
    }

    /// The piece `range` of the control `sdt`, whose words changed: Word would put back those of the file's properties it is
    /// tied to, or take them for the prompt of an empty one.
    fn control(&self, sdt: Node, range: std::ops::Range<usize>) -> String {
        let mut out = String::new();
        let mut from = range.start;
        let props = child(sdt, "sdtPr").into_iter().flat_map(|p| p.children());
        for gone in props.filter(|n| is(n, "dataBinding") || is(n, "showingPlcHdr")).map(|n| n.range()) {
            out.push_str(&self.text[from..gone.start]);
            from = gone.end;
        }
        out.push_str(&self.text[from..range.end]);
        out
    }

    /// A place that holds blocks (the document, a cell), with the `blocks` it has now.
    fn place(&self, node: Node, blocks: &[Value], out: &mut String) {
        let raw = self.raw(node);
        let name = raw[1..].split(is_name_end).next().unwrap_or_default().to_owned();
        let first = node.children().find(Node::is_element);
        let head = first.map_or(raw.find('>').map_or(raw, |i| &raw[..=i]), |f| &raw[..f.range().start - node.range().start]);
        out.push_str(head.strip_suffix("/>").map(|h| format!("{h}>")).as_deref().unwrap_or(head));
        out.extend(child(node, "tcPr").map(|p| self.raw(p)));
        let mut last_is_paragraph = false;
        for block in blocks {
            last_is_paragraph = self.block(block, out) || !block.is_null() && last_is_paragraph;
        }
        if is(&node, "tc") && !last_is_paragraph {
            out.push_str(&format!("<{}p/>", self.w));
        }
        // The last section's paper.
        out.extend(node.children().filter(|n| is(n, "sectPr")).map(|p| self.raw(p)));
        out.push_str(&format!("</{name}>"));
    }

    fn node(&self, at: &Value) -> Option<Node<'_, '_>> {
        let node = self.at.get(&(at.as_u64()? as usize)).copied();
        self.lost.set(self.lost.get() || node.is_none());
        node
    }

    /// Whether it was a paragraph.
    fn block(&self, block: &Value, out: &mut String) -> bool {
        if let Some(node) = self.node(block) {
            self.done.borrow_mut().insert(node.range().start);
            self.copy(node, out);
            return is(&node, "p");
        }
        if let Some(table) = self.node(&block["t"]) {
            // Some of its rows are gone, or new.
            let none = vec![];
            let mut rows = block["rows"].as_array().unwrap_or(&none).iter().peekable();
            let mut from = table.range().start;
            for row in table.descendants().filter(|n| is(n, "tr") && n.ancestors().skip(1).find(|a| is(a, "tbl")) == Some(table)) {
                out.push_str(&self.text[from..row.range().start]);
                while let Some(new) = rows.next_if(|r| r.is_object()) {
                    self.row(new, out);
                }
                if rows.next_if(|r| r.as_u64() == Some(row.range().start as u64)).is_some() {
                    self.copy(row, out);
                }
                from = row.range().end;
            }
            rows.for_each(|new| self.row(new, out));
            out.push_str(&self.text[from..table.range().end]);
            return false;
        }
        self.paragraph(block, out);
        true
    }

    /// A new row with the looks of another.
    fn row(&self, new: &Value, out: &mut String) {
        let Some(like) = self.node(&new["like"]).filter(|n| is(n, "tr")) else { return };
        out.push_str(&format!("<{}tr>", self.w));
        out.extend(child(like, "trPr").map(|p| self.raw(p)));
        let cells = like.descendants().filter(|n| is(n, "tc") && n.ancestors().skip(1).find(|a| is(a, "tr")) == Some(like));
        for cell in cells {
            // One that goes on from the row above is not on the page.
            let mine = new["cells"].as_array().into_iter().flatten().find(|c| c["like"].as_u64() == Some(cell.range().start as u64));
            self.place(cell, mine.and_then(|c| c["blocks"].as_array()).map_or(&[], Vec::as_slice), out);
        }
        out.push_str(&format!("</{}tr>", self.w));
    }

    fn paragraph(&self, block: &Value, out: &mut String) {
        let w = &self.w;
        let from = self.node(&block["p"]).filter(|n| is(n, "p"));
        // Its own name (`w14:paraId`) is not given twice.
        match from.filter(|n| self.done.borrow_mut().insert(n.range().start)) {
            Some(node) => {
                let raw = self.raw(node);
                let end = raw.find('>').unwrap_or(0);
                out.push_str(raw[..end].trim_end_matches('/'));
                out.push('>');
            }
            None => out.push_str(&format!("<{w}p>")),
        }
        let mut props = self.parts(from.and_then(|n| child(n, "pPr")));
        // Another style: with its own looks, not those the paragraph had.
        let is_new = block["style"].is_string();
        props.retain(|(name, _)| name != "sectPr" && (!is_new || name == "numPr"));
        let mut set = |name: &str, new: Option<String>| put(&mut props, PARAGRAPH, name, new);
        if let Some(style) = block["style"].as_str() {
            set("pStyle", Some(format!(r#"<{w}pStyle {w}val="{}"/>"#, escape(style))));
        }
        if let Some(align) = block["align"].as_str() {
            let align = if align == "justify" { "both" } else { align };
            set("jc", Some(format!(r#"<{w}jc {w}val="{}"/>"#, escape(align))));
        }
        if let Some(list) = block["list"].as_str() {
            let (id, level) = list.split_once(':').unwrap_or(("0", "0"));
            set("numPr", Some(format!(r#"<{w}numPr><{w}ilvl {w}val="{}"/><{w}numId {w}val="{}"/></{w}numPr>"#, escape(level), escape(id))));
            // Where it goes in is the list's to say; out of it, not at all.
            set("ind", (id == "0").then(|| format!(r#"<{w}ind {w}left="0" {w}firstLine="0"/>"#)));
        }
        if let Some(sect) = self.node(&block["end"]).filter(|n| is(n, "sectPr")) {
            set("sectPr", Some(self.raw(sect).to_owned()));
        }
        self.wrap("pPr", &props, out);
        self.see_filled(block);
        // The links and the like around the words, opened and closed as they come and go.
        let mut open: Vec<usize> = vec![];
        for item in block["r"].as_array().into_iter().flatten() {
            let around: Vec<usize> =
                item["w"].as_array().into_iter().flatten().filter_map(|n| self.node(n)).map(|n| n.range().start).collect();
            let same = open.iter().zip(&around).take_while(|(a, b)| a == b).count();
            while open.len() > same {
                out.push_str(self.around(open.pop()).1);
            }
            for at in &around[same..] {
                out.push_str(&self.around(Some(*at)).0);
                open.push(*at);
            }
            self.words(item, out);
        }
        while !open.is_empty() {
            out.push_str(self.around(open.pop()).1);
        }
        out.push_str(&format!("</{w}p>"));
    }

    /// Which of the controls in the paragraph `block` have other words than in the file.
    fn see_filled(&self, block: &Value) {
        let items = || block["r"].as_array().into_iter().flatten();
        let kept: Vec<std::ops::Range<usize>> =
            items().filter_map(|i| i["x"].as_str()?.split_once('-')).filter_map(|(a, b)| Some(a.parse().ok()?..b.parse().ok()?)).collect();
        let plain = |c: &char| !c.is_control() && !matches!(c, '\u{AD}' | '\u{2011}' | '\u{FEFF}');
        for at in items().flat_map(|i| i["w"].as_array().into_iter().flatten()) {
            let Some(sdt) = self.node(at).filter(|n| is(n, "sdt")) else { continue };
            let now = items().filter(|i| i["w"].as_array().is_some_and(|w| w.contains(at)));
            let now = now.flat_map(|i| i["t"].as_str().unwrap_or_default().chars()).filter(plain);
            let was = sdt.descendants().filter(|n| is(n, "t") && !kept.iter().any(|k| k.contains(&n.range().start)));
            if !now.eq(was.flat_map(|n| n.text().unwrap_or_default().chars()).filter(plain)) {
                self.filled.borrow_mut().insert(sdt.range().start);
            }
        }
    }

    /// What comes before and after the words in a link, a form's field…
    fn around(&self, at: Option<usize>) -> (std::borrow::Cow<'_, str>, &str) {
        let Some(node) = at.and_then(|at| self.at.get(&at)) else { return ("".into(), "") };
        let inner = child(*node, "sdtContent").unwrap_or(*node);
        let mut inside = inner.children().filter(|n| n.is_element() && !n.tag_name().name().ends_with("Pr"));
        let range = node.range();
        match (inside.next(), inner.children().rfind(|n| n.is_element())) {
            (Some(first), Some(last)) => {
                let head = range.start..first.range().start;
                let head =
                    if self.filled.borrow().contains(&range.start) { self.control(*node, head).into() } else { self.text[head].into() };
                (head, &self.text[last.range().end..range.end])
            }
            _ => ("".into(), ""),
        }
    }

    fn words(&self, item: &Value, out: &mut String) {
        let w = &self.w;
        // The run they were in, or the paragraph's own looks.
        let run = self.node(&item["r"]);
        let props = run.and_then(|r| if is(&r, "rPr") { Some(r) } else { child(r, "rPr") });
        let mut looks = self.parts(props);
        // Of a line added or deleted with Track changes: not looks.
        looks.retain(|(name, _)| !matches!(name.as_str(), "ins" | "del" | "moveFrom" | "moveTo"));
        // The grey of a prompt, which is no more one.
        let control = run.and_then(|r| r.ancestors().find(|n| is(n, "sdt")));
        if control.is_some_and(|c| child(c, "sdtPr").is_some_and(|p| child(p, "showingPlcHdr").is_some()) && self.is_filled(c)) {
            looks.retain(|(name, _)| name != "rStyle");
        }
        let own = &item["o"];
        let mut set = |name: &str, new: Option<String>| put(&mut looks, LETTERS, name, new);
        for (key, names) in [("b", ["b", "bCs"]), ("i", ["i", "iCs"])] {
            if let Some(on) = own[key].as_bool() {
                names.iter().for_each(|n| set(n, Some(if on { format!("<{w}{n}/>") } else { format!(r#"<{w}{n} {w}val="0"/>"#) })));
            }
        }
        if let Some(on) = own["s"].as_bool() {
            set("strike", Some(format!(r#"<{w}strike {w}val="{}"/>"#, u8::from(on))));
        }
        if let Some(on) = own["u"].as_bool() {
            set("u", Some(format!(r#"<{w}u {w}val="{}"/>"#, if on { "single" } else { "none" })));
        }
        if let Some(size) = own["size"].as_f64().map(|s| (s * 2.0).round().clamp(2.0, 3000.0)) {
            ["sz", "szCs"].iter().for_each(|n| set(n, Some(format!(r#"<{w}{n} {w}val="{size}"/>"#))));
        }
        if let Some(color) = own["color"].as_str().and_then(|c| hex(c.trim_start_matches('#'))) {
            set("color", Some(format!(r#"<{w}color {w}val="{}"/>"#, &color[1..])));
        }
        if let Some(back) = own["back"].as_str() {
            set("highlight", None);
            let fill = hex(back.trim_start_matches('#')).map_or("auto".into(), |c| c[1..].to_owned());
            set("shd", Some(format!(r#"<{w}shd {w}val="clear" {w}color="auto" {w}fill="{fill}"/>"#)));
        }
        if let Some(font) = own["font"].as_str().map(escape) {
            set("rFonts", Some(format!(r#"<{w}rFonts {w}ascii="{font}" {w}hAnsi="{font}" {w}cs="{font}"/>"#)));
        }
        let mut inner = String::new();
        if let Some((start, end)) = item["x"].as_str().and_then(|x| x.split_once('-')) {
            // As it was: a picture, a field, a note.
            let (Some(first), Ok(end)) = (start.parse().ok().and_then(|s| self.at.get(&s)), end.parse::<usize>()) else { return };
            let is_end = first.parent().is_some_and(|p| p.children().any(|n| n.range().end == end));
            if !is_end {
                return;
            }
            inner.push_str(&self.text[first.range().start..end]);
            if !first.parent().is_some_and(|p| is(&p, "r")) {
                return out.push_str(&inner);
            }
        }
        let mut word = String::new();
        let flush = |word: &mut String, inner: &mut String| {
            if !word.is_empty() {
                inner.push_str(&format!(r#"<{w}t xml:space="preserve">{}</{w}t>"#, escape(word)));
                word.clear();
            }
        };
        for c in item["t"].as_str().unwrap_or_default().chars() {
            match c {
                '\n' | '\t' => {
                    flush(&mut word, &mut inner);
                    inner.push_str(&format!("<{w}{}/>", if c == '\n' { "br" } else { "tab" }));
                }
                '\u{C}' => {
                    flush(&mut word, &mut inner);
                    inner.push_str(&format!(r#"<{w}br {w}type="page"/>"#));
                }
                // Word's own marks.
                '\u{AD}' | '\u{2011}' => {
                    flush(&mut word, &mut inner);
                    inner.push_str(&format!("<{w}{}/>", if c == '\u{AD}' { "softHyphen" } else { "noBreakHyphen" }));
                }
                // Put there by the page to hold a caret, or not allowed in XML.
                '\u{FEFF}' | '\u{FFFE}' | '\u{FFFF}' => {}
                c if c.is_control() => {}
                c => word.push(c),
            }
        }
        flush(&mut word, &mut inner);
        if !inner.is_empty() {
            out.push_str(&format!("<{w}r>"));
            self.wrap("rPr", &looks, out);
            out.push_str(&inner);
            out.push_str(&format!("</{w}r>"));
        }
    }

    fn parts(&self, props: Option<Node>) -> Vec<(String, String)> {
        let part = |n: Node| (n.tag_name().name().to_owned(), self.raw(n).to_owned());
        props.into_iter().flat_map(|p| p.children()).filter(Node::is_element).map(part).collect()
    }

    fn wrap(&self, name: &str, parts: &[(String, String)], out: &mut String) {
        if !parts.is_empty() {
            let inner: String = parts.iter().map(|(_, raw)| raw.as_str()).collect();
            out.push_str(&format!("<{0}{name}>{inner}</{0}{name}>", self.w));
        }
    }
}

/// Puts `new` in the place of `name`, or takes it out; a new one goes where `order` says.
fn put(parts: &mut Vec<(String, String)>, order: &str, name: &str, new: Option<String>) {
    let rank = |name: &str| order.find(&format!(" {name} ")).unwrap_or(usize::MAX);
    parts.retain(|(n, _)| n != name);
    if let Some(new) = new {
        let at = parts.iter().position(|(n, _)| rank(n) > rank(name)).unwrap_or(parts.len());
        parts.insert(at, (name.to_owned(), new));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

    fn file(body: &str) -> Vec<u8> {
        let links = |list: &[(&str, &str)]| {
            let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
            let one = |(k, to): &(&str, &str)| format!(r#"<Relationship Id="{k}" Type="{kind}/{k}" Target="{to}"/>"#);
            format!("<Relationships>{}</Relationships>", list.iter().map(one).collect::<String>())
        };
        let styles = format!(
            r#"<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style></w:styles>"#
        );
        let numbering = format!(
            r#"<w:numbering {NS}><w:abstractNum w:abstractNumId="4"><w:lvl w:ilvl="0"><w:start w:val="3"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="7"><w:abstractNumId w:val="4"/></w:num></w:numbering>"#
        );
        let document = format!("<w:document {NS}><w:body>{body}</w:body></w:document>");
        super::super::zip::pack(&[
            ("_rels/.rels".into(), links(&[("officeDocument", "word/document.xml")]).into_bytes()),
            ("word/_rels/document.xml.rels".into(), links(&[("styles", "styles.xml"), ("numbering", "numbering.xml")]).into_bytes()),
            ("word/styles.xml".into(), styles.into_bytes()),
            ("word/numbering.xml".into(), numbering.into_bytes()),
            ("word/other.bin".into(), vec![1, 2, 3]),
            ("word/document.xml".into(), document.into_bytes()),
        ])
    }

    fn html(bytes: &[u8]) -> String {
        read(&Zip::new(bytes.to_vec()).unwrap()).unwrap().html
    }

    fn body(bytes: &[u8]) -> String {
        let text = Zip::new(bytes.to_vec()).unwrap().text("word/document.xml").unwrap();
        let from = text.find("<w:body>").unwrap() + 8;
        text[from..text.find("</w:body>").unwrap()].to_owned()
    }

    /// Where `what` is in the document's XML, which is its name on the page.
    fn at(bytes: &[u8], what: &str) -> usize {
        Zip::new(bytes.to_vec()).unwrap().text("word/document.xml").unwrap().find(what).unwrap()
    }

    #[test]
    fn a_page_has_the_looks_of_the_file() {
        let file = file(
            r#"<w:p><w:pPr><w:pStyle w:val="H1"/></w:pPr><w:r><w:t>A &lt; b</w:t></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:rPr><w:color w:val="C00000"/></w:rPr><w:t>red</w:t></w:r></w:p><w:tbl><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#,
        );
        let html = html(&file);
        assert!(html.contains("A &lt; b") && html.contains("data-n=\"7:0\"") && html.contains("cell"));
        for css in [
            "font-size:16pt",
            "font-weight:bold",
            "color:#C00000",
            "break-after:avoid",
            "padding-left:calc(36pt + var(--edge));text-indent:-18pt",
        ] {
            assert!(html.contains(css), "{css}");
        }
        assert!(html.contains("\"w\":595.") && html.contains("[3,\"decimal\",\"%1.\"]"));
        assert!(!html.contains("<script>") && html.contains("width:100pt"));
    }

    #[test]
    fn what_is_typed_goes_back_and_the_rest_stays() {
        let bytes = file(
            r#"<w:p w:rsidR="1"><w:pPr><w:pStyle w:val="H1"/><w:jc w:val="left"/></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>One</w:t></w:r></w:p><w:p><w:r><w:t>Two</w:t></w:r><w:bookmarkStart w:id="1" w:name="x"/></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/>"#,
        );
        let spot = |what: &str| at(&bytes, what);
        let (one, two, table) = (spot("<w:p w:rsidR"), spot("<w:p><w:r><w:t>Two"), spot("<w:tbl>"));
        let edits = json!({ spot("<w:body>").to_string(): [
            {"p": one, "align": "center", "r": [{"r": spot("<w:r><w:rPr>"), "o": {"b": true, "size": 14}, "w": [], "t": "1 & <2>\n\t"}]},
            {"p": one, "style": "Normal", "r": [{"r": null, "o": {}, "w": [], "t": "new"}]},
            two, table,
        ]});
        let out = save(&bytes, &edits.to_string()).unwrap();
        assert_eq!(
            body(&out),
            r#"<w:p w:rsidR="1"><w:pPr><w:pStyle w:val="H1"/><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:bCs/><w:i/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr><w:t xml:space="preserve">1 &amp; &lt;2&gt;</w:t><w:br/><w:tab/></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:t xml:space="preserve">new</w:t></w:r></w:p><w:p><w:r><w:t>Two</w:t></w:r><w:bookmarkStart w:id="1" w:name="x"/></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/>"#
        );
        assert_eq!(Zip::new(out).unwrap().get("word/other.bin").unwrap(), [1, 2, 3]);
        assert_eq!(save(&bytes, "{}").unwrap(), bytes);
        // A row more, and a cell left with nothing: it has a paragraph all the same.
        let row = spot("<w:tr>");
        let edits = json!({ spot("<w:body>").to_string(): [{"t": table, "rows": [row, {"like": row, "cells": []}]}] });
        let out = body(&save(&bytes, &edits.to_string()).unwrap());
        assert!(out.ends_with("</w:tr><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:sectPr/>"), "{out}");
        // Edits of another file are not written in this one.
        for edits in [json!({ spot("<w:body>").to_string(): [3] }), json!({"3": []})] {
            assert!(save(&bytes, &edits.to_string()).unwrap_err().contains("as it was before"));
        }
    }

    #[test]
    fn each_cell_of_a_new_row_has_its_own_words() {
        let bytes = file(
            r#"<w:tbl><w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr><w:tc><w:p/></w:tc><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"#,
        );
        let (row, a, b) = (at(&bytes, "<w:tr>"), at(&bytes, "<w:tc><w:p/>"), at(&bytes, "<w:tc><w:tcPr>"));
        let cell = |like: usize, t: &str| json!({"like": like, "blocks": [{"p": null, "r": [{"r": null, "o": {}, "w": [], "t": t}]}]});
        for cells in [json!([cell(a, "first"), cell(b, "second")]), json!([cell(b, "second")])] {
            let edits =
                json!({ at(&bytes, "<w:body>").to_string(): [{"t": at(&bytes, "<w:tbl>"), "rows": [{"like": row, "cells": cells}]}] });
            let out = body(&save(&bytes, &edits.to_string()).unwrap());
            assert!(out.contains(r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p><w:r><w:t xml:space="preserve">second"#), "{out}");
        }
    }

    #[test]
    fn a_filled_control_is_no_longer_a_prompt() {
        let control = |text: &str| {
            format!(
                r#"<w:sdt><w:sdtPr><w:id w:val="1"/><w:showingPlcHdr/><w:dataBinding w:xpath="x"/></w:sdtPr><w:sdtContent><w:r><w:rPr><w:rStyle w:val="Grey"/><w:b/></w:rPr><w:t>{text}</w:t></w:r></w:sdtContent></w:sdt>"#
            )
        };
        let bytes = file(&format!("<w:p>{}{}</w:p>", control("Name?"), control("Town?")));
        let (one, two) = (at(&bytes, "<w:sdt>"), at(&bytes, "</w:sdt><w:sdt>") + 8);
        let run = |t: &str| at(&bytes, t) - r#"<w:r><w:rPr><w:rStyle w:val="Grey"/><w:b/></w:rPr><w:t>"#.len();
        let edits = json!({ at(&bytes, "<w:body>").to_string(): [{"p": at(&bytes, "<w:p>"), "r": [
            {"r": run("Name?"), "w": [one], "o": {}, "t": "Sam"}, {"r": run("Town?"), "w": [two], "o": {}, "t": "Town?"},
        ]}]});
        let out = body(&save(&bytes, &edits.to_string()).unwrap());
        assert!(out.contains(
            r#"<w:sdt><w:sdtPr><w:id w:val="1"/></w:sdtPr><w:sdtContent><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Sam"#
        ));
        assert!(out.contains(&control("Town?").replace("<w:t>", r#"<w:t xml:space="preserve">"#)), "{out}");
        // In a control of its own lines.
        let bytes = file(&control("X").replace("<w:r>", "<w:p><w:r>").replace("</w:r>", "</w:r></w:p>"));
        let edits = json!({ at(&bytes, "<w:sdtContent>").to_string(): [{"p": at(&bytes, "<w:p>"), "r": [{"r": at(&bytes, "<w:r>"), "w": [], "o": {}, "t": "Y"}]}] });
        let out = body(&save(&bytes, &edits.to_string()).unwrap());
        assert!(!out.contains("showingPlcHdr") && !out.contains("dataBinding") && !out.contains("rStyle") && out.contains(">Y<"), "{out}");
    }

    #[test]
    fn marks_of_word_stay_marks() {
        let bytes = file(
            r#"<w:p><w:pPr><w:rPr><w:b/><w:ins w:id="5" w:author="A"/></w:rPr></w:pPr></w:p><w:p><w:pPr><w:bidi/><w:jc w:val="right"/></w:pPr><w:r><w:t>r</w:t></w:r></w:p><w:p><w:pPr><w:tabs><w:tab w:val="&lt;/style&gt;*/" w:pos="9"/></w:tabs></w:pPr></w:p>"#,
        );
        let edits = json!({ at(&bytes, "<w:body>").to_string(): [
            {"p": at(&bytes, "<w:p>"), "r": [{"r": at(&bytes, "<w:rPr>"), "w": [], "o": {}, "t": "\u{FEFF}a\u{200B}b\u{AD}c\u{2011}d"}]},
        ]});
        let out = body(&save(&bytes, &edits.to_string()).unwrap());
        assert!(
            out.ends_with(
                "<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">a\u{200B}b</w:t><w:softHyphen/><w:t xml:space=\"preserve\">c</w:t><w:noBreakHyphen/><w:t xml:space=\"preserve\">d</w:t></w:r></w:p>"
            ),
            "{out}"
        );
        let html = html(&bytes);
        assert!(html.contains("text-align:end;direction:rtl"));
        assert_eq!(html.matches("</style>").count(), 1);
    }

    #[test]
    fn a_table_of_contents_is_not_cut_in_two() {
        let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
        let bytes = file(&format!(
            "<w:p>{}{}<w:r><w:t>a</w:t></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p><w:p>{}</w:p><w:p><w:r><w:t>free</w:t></w:r></w:p>",
            mark("begin"),
            mark("separate"),
            mark("end")
        ));
        assert_eq!(html(&bytes).matches("data-g=").count(), 3);
        let first = at(&bytes, "<w:p>");
        let edits = json!({ at(&bytes, "<w:body>").to_string(): [first] });
        assert!(save(&bytes, &edits.to_string()).unwrap_err().contains("table of contents"));
        // One of many whole ones goes.
        let whole = format!("<w:p>{}{}{}</w:p>", mark("begin"), mark("separate"), mark("end"));
        let bytes = file(&whole.repeat(13));
        let edits =
            json!({ at(&bytes, "<w:body>").to_string(): (0..12).map(|i| at(&bytes, "<w:p>") + i * whole.len()).collect::<Vec<_>>() });
        assert_eq!(body(&save(&bytes, &edits.to_string()).unwrap()), whole.repeat(12));
    }
}
