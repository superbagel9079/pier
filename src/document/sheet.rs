//! Excel files: read as cells, made from tables or CSV.

use super::source::{Look, escape};
use super::word::{XML, core, tint};
use super::zip::{Zip, pack};
use super::{Rgb, rgb, theme, toned};
use roxmltree::Node;
use std::collections::HashMap;
use std::sync::LazyLock;

pub mod edit;

/// A book keeps this many cells at most, empty ones between two others included.
const CELLS: usize = 1_000_000;
/// Excel's own last column.
pub const COLUMNS: usize = 16_384;
/// Its last row.
pub const ROWS: usize = 1_048_576;
/// The letters it keeps in a cell.
const CELL: usize = 32_767;
/// So many letters count as one more cell.
const LETTERS: usize = 256;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Empty,
    Number(f64),
    Text(String),
    Yes(bool),
    Error(String),
}

/// How sure a cell's value is, after a change in the book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Known,
    /// About to be worked out again.
    Due,
    /// Its formula has something Pier does not know: Excel will work it out.
    Unknown,
}

/// A cell: its row and its column, from 0.
pub type Place = (usize, usize);
pub type Area = (Place, Place);

#[derive(Clone, Debug, Default)]
pub struct Cell {
    /// As Excel shows it.
    pub text: String,
    pub value: Value,
    pub formula: Option<Box<str>>,
    /// Which of the book's looks it has.
    pub look: u32,
    pub state: State,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellLook {
    pub bold: bool,
    pub italic: bool,
    pub color: Option<Rgb>,
    pub fill: Option<Rgb>,
    /// `left`, `center` or `right`; else numbers go right, words left.
    pub align: Option<String>,
    format: String,
    /// On a protected sheet, it may still be changed.
    unlocked: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
    /// In letters, for the columns that have their own.
    pub widths: HashMap<usize, f32>,
    /// Too big: the rows after these are only in the file.
    pub cut: bool,
    /// The rows not shown (a filter's too), in order; each with how many of those shown come before it.
    hidden: Vec<(usize, usize)>,
    /// Cells shown as one, written in the first.
    pub merges: Vec<Area>,
    /// The part of the file it is in.
    part: String,
    protected: bool,
    /// The looks of the empty cells that are not in `rows`, in order; then of whole rows, and of columns (from, to).
    blanks: Vec<(Place, u32)>,
    row_looks: HashMap<usize, u32>,
    column_looks: Vec<(usize, usize, u32)>,
    /// What one array formula or data table fills: from its first cell, to its last.
    arrays: HashMap<Place, Place>,
    /// The headings and the totals of tables, whose words are in the table's own part too.
    heads: Vec<Area>,
    /// Tables, whole.
    tables: Vec<Area>,
    /// Where a filter is, and its columns that hide rows.
    filters: Vec<(Area, Vec<usize>)>,
    /// The last row and the last column with a comment or a link.
    noted: Place,
    /// Why its rows and columns can only be moved in Excel.
    fixed: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Book {
    pub sheets: Vec<Sheet>,
    pub looks: Vec<CellLook>,
    /// Too big: only its first rows are here.
    pub cut: bool,
    /// Days are counted from 1904, in old files made on a Mac.
    mac: bool,
    /// All its sheets, the hidden ones too.
    names: Vec<String>,
}

impl Sheet {
    /// How many rows are shown before row `r`.
    pub fn line(&self, r: usize) -> usize {
        r - self.hidden.partition_point(|h| h.0 < r)
    }

    /// The row shown after `line` others.
    pub fn row(&self, line: usize) -> usize {
        line + self.hidden.partition_point(|h| h.1 <= line)
    }

    pub fn is_hidden(&self, r: usize) -> bool {
        self.hidden.binary_search_by_key(&r, |h| h.0).is_ok()
    }
}

fn is(node: &Node, name: &str) -> bool {
    node.tag_name().name() == name
}

fn is_on(node: &Node, name: &str) -> bool {
    matches!(node.attribute(name), Some("1" | "true"))
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| is(n, name))
}

/// `BC12` as its row and column, from 0.
pub fn place(name: &str) -> Option<(usize, usize)> {
    let name = name.replace('$', "");
    let split = name.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = name.split_at(split);
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let column = letters.bytes().fold(0, |n, c| n * 26 + (c.to_ascii_uppercase() - b'A') as usize + 1) - 1;
    let row: usize = digits.parse().ok()?;
    (column < COLUMNS && (1..=ROWS).contains(&row)).then(|| (row - 1, column))
}

/// `A1:B3`, or `A1` alone.
fn area(name: &str) -> Option<Area> {
    let (from, to) = name.split_once(':').unwrap_or((name, name));
    Some((place(from)?, place(to)?))
}

/// The cells from `first` to `last`; whole columns too: `A:C`.
fn range(first: &str, last: &str) -> Option<Area> {
    let column = |name: &str| place(&format!("{name}1")).filter(|_| !name.contains(|c: char| c.is_ascii_digit())).map(|p| p.1);
    let (a, b) = match (place(first), place(last)) {
        (Some(a), Some(b)) => (a, b),
        _ => ((0, column(first)?), (ROWS - 1, column(last)?)),
    };
    Some(((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '$' | '_' | '.' | '\\')
}

/// Where the first thing written in a formula ends: a text or the name of a sheet in its quotes, the columns of a table or
/// another file between brackets, an error, a word, or one sign.
fn piece(rest: &str) -> usize {
    let Some(c) = rest.chars().next() else { return 0 };
    match c {
        '"' | '\'' => {
            let mut end = 1;
            while let Some(i) = rest[end..].find(c) {
                end += i + 1;
                if !rest[end..].starts_with(c) {
                    return end;
                }
                end += 1;
            }
            rest.len()
        }
        '[' => {
            // `'[` is a letter of a column's name.
            let (mut open, mut is_letter) = (0, false);
            let close = rest.find(|c| {
                if !std::mem::take(&mut is_letter) {
                    is_letter = c == '\'';
                    open += i32::from(c == '[') - i32::from(c == ']');
                }
                open == 0
            });
            close.map_or(rest.len(), |i| i + 1)
        }
        '#' => ["#REF!", "#N/A", "#NAME?", "#DIV/0!", "#VALUE!", "#NULL!", "#NUM!"]
            .iter()
            .find(|e| rest.starts_with(**e))
            .map_or(1, |e| e.len()),
        c if is_word(c) => rest.find(|c| !is_word(c)).unwrap_or(rest.len()),
        c => c.len_utf8(),
    }
}

/// `formula` as it is so many cells further, as Excel copies one: `$A1` keeps its column.
pub fn moved(formula: &str, down: isize, right: isize) -> String {
    let shift = |n: usize, by: isize, end: usize| (n as isize + by).rem_euclid(end as isize) as usize;
    let mut out = String::with_capacity(formula.len());
    let mut at = 0;
    while let Some(c) = formula[at..].chars().next() {
        let rest = &formula[at..];
        let end = piece(rest);
        let (word, next) = (&rest[..end], rest[end..].chars().next());
        at += end;
        let split = word.find(|c: char| c.is_ascii_digit()).unwrap_or(word.len());
        let (letters, digits) = word.split_at(split);
        let of_range = next == Some(':') || out.ends_with(':');
        let bare = letters.trim_matches('$');
        let is_ref = !is_word(c) || matches!(next, Some('(' | '!' | '['));
        let column = place(&format!("{bare}1")).map(|p| p.1);
        let row = digits.parse::<usize>().ok().filter(|r| (1..=ROWS).contains(r));
        let has = (!bare.is_empty() && column.is_some(), row.is_some());
        if is_ref
            || !(has == (true, true) || of_range && (has == (true, false) && digits.is_empty() || has == (false, true) && bare.is_empty()))
        {
            out.push_str(word);
            continue;
        }
        if let Some(c) = column.filter(|_| has.0) {
            let fixed = letters.starts_with('$');
            out.push_str(if fixed { "$" } else { "" });
            out.push_str(&self::column(if fixed { c } else { shift(c, right, COLUMNS) }));
        }
        if let Some(r) = row {
            let fixed = letters.ends_with('$');
            out.push_str(if fixed { "$" } else { "" });
            out.push_str(&(if fixed { r } else { shift(r - 1, down, ROWS) + 1 }).to_string());
        }
    }
    out
}

/// The letters of column `c`, from 0.
pub fn column(mut c: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            return name;
        }
        c = c / 26 - 1;
    }
}

/// The part that names the sheets.
fn main(zip: &Zip) -> String {
    zip.links("").into_values().find(|(kind, _)| kind == "officeDocument").map_or("xl/workbook.xml".into(), |(_, to)| to)
}

pub fn read(zip: &Zip) -> Result<Book, String> {
    let main = main(zip);
    let text = zip.text(&main).ok_or("This is not an Excel file.")?;
    let xml = super::xml(&text)?;
    let links = zip.links(&main);
    let part = |kind: &str| links.values().find(|(k, _)| k == kind).and_then(|(_, to)| zip.text(to));
    let words = part("sharedStrings").map(|t| strings(&t)).unwrap_or_default();
    let colors = part("theme").map(|t| theme(&t)).unwrap_or_default();
    let mut book = Book { looks: part("styles").map(|t| looks(&t, &colors)).unwrap_or_default(), ..Default::default() };
    let mac = xml.descendants().any(|n| is(&n, "workbookPr") && matches!(n.attribute("date1904"), Some("1" | "true")));
    book.mac = mac;
    book.names = xml.descendants().filter(|n| is(n, "sheet")).filter_map(|n| n.attribute("name")).map(str::to_owned).collect();
    let mut room = CELLS;
    // What stands for the same cell of several sheets does not follow when the rows of one of them move.
    let mut spans = is_across(&text);
    // shortcut: a hidden sheet is not read, so a formula that reads one waits for Excel; when someone misses it.
    for sheet in xml.descendants().filter(|n| is(n, "sheet")) {
        let id = sheet.attributes().find(|a| a.name() == "id").map(|a| a.value()).unwrap_or_default();
        let Some((kind, to)) = links.get(id) else { continue };
        if kind != "worksheet" {
            continue;
        }
        if matches!(sheet.attribute("state"), Some("hidden" | "veryHidden")) {
            spans |= zip.text(to).is_some_and(|t| is_across(&t));
            continue;
        }
        let mut out = Sheet { name: sheet.attribute("name").unwrap_or_default().to_owned(), part: to.clone(), ..Default::default() };
        let text = zip.text(to).ok_or("The file is damaged.")?;
        let xml = super::xml(&text)?;
        rules(&xml, zip, &mut out);
        out.cut = !cells(&xml, &words, &book.looks, mac, &mut out, &mut room);
        book.cut |= out.cut;
        out.blanks.sort_unstable();
        book.sheets.push(out);
    }
    if book.sheets.is_empty() {
        return Err("There is no sheet in this file.".into());
    }
    let has = |kind: &str| links.values().any(|(k, _)| k == kind);
    let why = match () {
        _ if spans => Some("a formula or a name that reads several sheets at once"),
        _ if has("xlMacrosheet") || has("xlIntlMacrosheet") => Some("macros of Excel 4"),
        _ if has("revisionHeaders") => Some("a list of its changes"),
        _ if has("volatileDependencies") || part("connections").is_some_and(|t| t.contains("parameter ")) => {
            Some("data that comes from elsewhere")
        }
        _ => None,
    };
    for sheet in book.sheets.iter_mut().filter(|s| s.fixed.is_none()) {
        sheet.fixed = why.map(|why| format!("This book has {why}: {IN_EXCEL}"));
    }
    for (_, to) in links.values().filter(|(k, _)| k == "pivotCacheDefinition") {
        let text = zip.text(to).unwrap_or_default();
        let Ok(xml) = super::xml(&text) else { continue };
        for from in xml.descendants().filter(|n| n.has_attribute("ref")).filter_map(|n| n.attribute("sheet")) {
            for sheet in book.sheets.iter_mut().filter(|s| s.name.to_lowercase() == from.to_lowercase()) {
                sheet.fixed = Some(format!("A pivot table is made from this sheet: {IN_EXCEL}"));
            }
        }
    }
    calculate(&mut book, mac, &mut room);
    Ok(book)
}

/// Whether a formula in `text` reads the same cell of several sheets, as `Jan:Mar!B2` does.
fn is_across(text: &str) -> bool {
    let word = |text: &str| text.len() - text.trim_end_matches(is_word).len();
    text.match_indices('!').any(|(at, _)| {
        let before = &text[..at];
        if let Some(name) = before.strip_suffix('\'') {
            return name.rfind('\'').is_some_and(|start| name[start..].contains(':'));
        }
        let Some(first) = before[..at - word(before)].strip_suffix(':').filter(|_| word(before) > 0) else { return false };
        let first = &first[first.len() - word(first)..];
        !first.is_empty() && place(first).is_none()
    })
}

fn strings(text: &str) -> Vec<String> {
    let Ok(xml) = super::xml(text) else { return vec![] };
    xml.root_element().children().filter(|n| is(n, "si")).map(letters).collect()
}

/// The letters in `node`, without how to say them (`rPh`, in Japanese).
fn letters(node: Node) -> String {
    node.descendants().filter(|n| is(n, "t") && !n.ancestors().any(|a| is(&a, "rPh"))).filter_map(|n| n.text()).collect()
}

fn looks(text: &str, theme: &HashMap<String, Rgb>) -> Vec<CellLook> {
    const NAMES: [&str; 12] =
        ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
    let Ok(xml) = super::xml(text) else { return vec![] };
    let root = xml.root_element();
    let list = |name: &str| child(root, name).map(|n| n.children().filter(Node::is_element).collect::<Vec<_>>()).unwrap_or_default();
    let color = |n: Node| {
        let base = match (n.attribute("rgb"), n.attribute("theme")) {
            (Some(hex), _) => rgb(hex)?,
            (_, Some(i)) => *theme.get(*NAMES.get(i.parse::<usize>().ok()?)?)?,
            _ => return None,
        };
        Some(toned(base, n.attribute("tint").and_then(|t| t.parse().ok()).unwrap_or(0.0)))
    };
    let on = |n: Option<Node>| n.is_some_and(|n| !matches!(n.attribute("val"), Some("0" | "false")));
    // Excel takes 255 letters at most.
    let code = |n: &Node| Some(n.attribute("formatCode")?.chars().take(255).collect::<String>());
    let formats: HashMap<&str, String> = list("numFmts").iter().filter_map(|n| Some((n.attribute("numFmtId")?, code(n)?))).collect();
    let (fonts, fills) = (list("fonts"), list("fills"));
    let look = |x: &Node| {
        let at = |name: &str| x.attribute(name).and_then(|i| i.parse::<usize>().ok()).unwrap_or(0);
        let font = fonts.get(at("fontId")).copied();
        let pattern =
            fills.get(at("fillId")).and_then(|f| child(*f, "patternFill")).filter(|p| p.attribute("patternType") == Some("solid"));
        let id = x.attribute("numFmtId").unwrap_or("0");
        CellLook {
            bold: on(font.and_then(|f| child(f, "b"))),
            italic: on(font.and_then(|f| child(f, "i"))),
            color: font.and_then(|f| child(f, "color")).and_then(color),
            fill: pattern.and_then(|p| child(p, "fgColor")).and_then(color),
            align: child(*x, "alignment").and_then(|a| a.attribute("horizontal")).map(str::to_owned),
            format: formats.get(id).map_or_else(|| builtin(id).to_owned(), Clone::clone),
            unlocked: child(*x, "protection").is_some_and(|p| matches!(p.attribute("locked"), Some("0" | "false"))),
        }
    };
    list("cellXfs").iter().map(look).collect()
}

/// The formats every Excel knows by number.
fn builtin(id: &str) -> &'static str {
    match id {
        "1" => "0",
        "2" => "0.00",
        "3" | "37" | "38" => "#,##0",
        "4" | "39" | "40" => "#,##0.00",
        "9" => "0%",
        "10" => "0.00%",
        "14" => "yyyy-mm-dd",
        "15" => "d-mmm-yy",
        "16" => "d-mmm",
        "17" => "mmm-yy",
        "18" => "h:mm AM/PM",
        "19" => "h:mm:ss AM/PM",
        "20" => "h:mm",
        "21" => "h:mm:ss",
        "45" => "mm:ss",
        "46" => "[h]:mm:ss",
        "22" => "yyyy-mm-dd h:mm",
        "49" => "@",
        _ => "General",
    }
}

const IN_EXCEL: &str = "add or take out its rows and columns in Excel";

/// What says which cells may be changed, and how. What Pier does not know may name cells: then none is moved.
fn rules(xml: &roxmltree::Document, zip: &Zip, out: &mut Sheet) {
    let areas = |n: Node| n.children().filter_map(|n| area(n.attribute("ref")?)).collect();
    let mut fixed = None;
    let furthest = |a: Place, b: Place| (a.0.max(b.0), a.1.max(b.1));
    for node in xml.root_element().children().filter(Node::is_element) {
        match node.tag_name().name() {
            "sheetProtection" => out.protected = is_on(&node, "sheet"),
            "mergeCells" => out.merges = areas(node),
            "hyperlinks" => out.noted = areas(node).into_iter().fold(out.noted, |last, a: Area| furthest(last, a.1)),
            "autoFilter" => {
                if let Some(all) = node.attribute("ref").and_then(area) {
                    let id = |n: Node| Some(all.0.1 + n.attribute("colId")?.parse::<usize>().ok()?);
                    out.filters.push((all, node.children().filter_map(id).collect()));
                }
            }
            "extLst" => {
                let known = ["conditionalFormattings", "dataValidations", "sparklineGroups", "slicerList", "PLV"];
                let is_known = |n: Node| n.children().filter(Node::is_element).all(|n| known.contains(&n.tag_name().name()));
                if !node.children().filter(Node::is_element).all(is_known) {
                    fixed = Some("something Pier does not know");
                }
            }
            "sheetPr"
            | "dimension"
            | "sheetViews"
            | "sheetFormatPr"
            | "cols"
            | "sheetData"
            | "sheetCalcPr"
            | "protectedRanges"
            | "sortState"
            | "phoneticPr"
            | "conditionalFormatting"
            | "dataValidations"
            | "printOptions"
            | "pageMargins"
            | "pageSetup"
            | "headerFooter"
            | "rowBreaks"
            | "colBreaks"
            | "customProperties"
            | "ignoredErrors"
            | "drawing"
            | "drawingHF"
            | "legacyDrawing"
            | "legacyDrawingHF"
            | "picture"
            | "tableParts" => {}
            "controls" | "oleObjects" | "AlternateContent" => fixed = Some("buttons or other objects"),
            "customSheetViews" => fixed = Some("custom views"),
            "scenarios" => fixed = Some("scenarios"),
            _ => fixed = Some("something Pier does not know"),
        }
    }
    for (kind, to) in zip.links(&out.part).values() {
        match kind.as_str() {
            "table" | "drawing" | "hyperlink" | "printerSettings" | "image" | "customProperty" | "slicer" => {}
            "comments" | "threadedComment" | "vmlDrawing" => {
                let text = zip.text(to).unwrap_or_default();
                match super::xml(&text) {
                    Ok(xml) if kind == "vmlDrawing" => {
                        if xml.descendants().filter(|n| is(n, "ClientData")).any(|n| n.attribute("ObjectType") != Some("Note")) {
                            fixed = Some("buttons or other objects");
                        }
                    }
                    Ok(xml) => {
                        let places = xml.descendants().filter_map(|n| place(n.attribute("ref")?));
                        out.noted = places.fold(out.noted, furthest);
                    }
                    Err(_) => fixed = Some("comments Pier cannot read"),
                }
            }
            "pivotTable" => fixed = Some("a pivot table"),
            "ctrlProp" | "oleObject" | "package" | "control" => fixed = Some("buttons or other objects"),
            _ => fixed = Some("something Pier does not know"),
        }
    }
    out.fixed = fixed.map(|what| format!("This sheet has {what}: {IN_EXCEL}"));
    for (_, to) in zip.links(&out.part).values().filter(|(kind, _)| kind == "table") {
        let Some(text) = zip.text(to) else { continue };
        let Ok(xml) = super::xml(&text) else { continue };
        let table = xml.root_element();
        let Some((from, to)) = table.attribute("ref").and_then(area) else { continue };
        out.tables.push((from, to));
        if table.attribute("headerRowCount") != Some("0") {
            out.heads.push((from, (from.0, to.1)));
        }
        if table.attribute("totalsRowCount").is_some_and(|n| n != "0") {
            out.heads.push(((to.0, from.1), to));
        }
    }
}

/// The rows of a sheet's data, each with its place: one without a number follows the one before.
fn rows<'a, 'i>(data: Node<'a, 'i>) -> impl Iterator<Item = (usize, Node<'a, 'i>)> {
    let mut next = 0;
    data.children().filter(|n| is(n, "row")).map(move |row| {
        let r = row.attribute("r").and_then(|r| r.parse::<usize>().ok()).map_or(next, |r| r.saturating_sub(1));
        next = r + 1;
        (r, row)
    })
}

/// The same for the cells of a row.
fn row_cells<'a, 'i>(row: Node<'a, 'i>) -> impl Iterator<Item = (usize, Node<'a, 'i>)> {
    let mut next = 0;
    row.children().filter(|n| is(n, "c")).map(move |cell| {
        let c = cell.attribute("r").and_then(place).map_or(next, |(_, c)| c);
        next = c + 1;
        (c, cell)
    })
}

/// Without the marks of what came after Excel 2007, those that `written` puts back; the others stay, or they would be lost.
fn unmarked(formula: &str) -> String {
    let (mut out, mut rest) = (String::new(), formula);
    while let Some(at) = rest.find("_xlfn.") {
        let after = &rest[at + 6..];
        let name = after.strip_prefix("_xlws.").unwrap_or(after);
        let end = name.find(|c: char| !c.is_alphanumeric() && c != '.').unwrap_or(name.len());
        let is_known = function(&name[..end]).is_some_and(|f| !f.mark.is_empty());
        out.push_str(&rest[..if is_known { at } else { at + 6 }]);
        rest = if is_known { name } else { after };
    }
    out + rest
}

/// The formulas written once for many cells, by their number: the first cell, and its formula.
fn shared<'a>(data: Node<'a, '_>) -> HashMap<&'a str, (Place, &'a str)> {
    let first = |n: Node<'a, '_>| {
        let text = n.text().filter(|t| !t.is_empty() && n.attribute("t") == Some("shared"))?;
        Some((n.attribute("si")?, (n.parent()?.attribute("r").and_then(place)?, text)))
    };
    data.descendants().filter(|n| is(n, "f")).filter_map(first).collect()
}

/// False when `room` was too small for all of them.
fn cells(xml: &roxmltree::Document, words: &[String], looks: &[CellLook], mac: bool, out: &mut Sheet, room: &mut usize) -> bool {
    for node in xml.root_element().children() {
        if is(&node, "cols") {
            for col in node.children().filter(|n| is(n, "col")).take(COLUMNS) {
                let n = |name: &str| col.attribute(name).and_then(|v| v.parse::<f32>().ok());
                let (Some(min), Some(max)) = (n("min"), n("max")) else { continue };
                let width = if is_on(&col, "hidden") { 0.0 } else { n("width").unwrap_or(8.43) };
                if let Some(look) = col.attribute("style").and_then(|s| s.parse().ok()) {
                    out.column_looks.push(((min as usize).max(1) - 1, (max as usize).max(1) - 1, look));
                }
                for c in (min as usize).max(1)..=(max as usize).min(COLUMNS).min(min as usize + 512) {
                    out.widths.insert(c - 1, width);
                }
            }
        }
        if !is(&node, "sheetData") {
            continue;
        }
        let shared = shared(node);
        for (r, row) in rows(node) {
            if let Some(look) = row.attribute("s").and_then(|s| s.parse().ok()).filter(|_| row.has_attribute("customFormat")) {
                out.row_looks.insert(r, look);
            }
            if is_on(&row, "hidden") && r < ROWS && out.hidden.last().is_none_or(|h| h.0 < r) {
                out.hidden.push((r, r - out.hidden.len()));
            }
            let mut cells: Vec<Cell> = vec![];
            for (at, c) in row_cells(row) {
                let v = child(c, "v").and_then(|v| v.text()).unwrap_or_default();
                let value = match c.attribute("t") {
                    Some("s") => Value::Text(v.parse::<usize>().ok().and_then(|i| words.get(i)).cloned().unwrap_or_default()),
                    Some("inlineStr") => Value::Text(child(c, "is").map(letters).unwrap_or_default()),
                    Some("str") => Value::Text(v.to_owned()),
                    Some("b") => Value::Yes(v == "1"),
                    Some("e") => Value::Error(v.to_owned()),
                    Some("d") => Value::Text(v.to_owned()),
                    _ => v.parse().map_or(Value::Empty, Value::Number),
                };
                let f = child(c, "f");
                if let Some(f) = f.filter(|f| matches!(f.attribute("t"), Some("array" | "dataTable")))
                    && let Some((from, to)) = f.attribute("ref").and_then(area)
                {
                    out.arrays.insert(from, to);
                    if f.attribute("t") == Some("dataTable") {
                        out.fixed = Some(format!("This sheet has a what-if table: {IN_EXCEL}"));
                    }
                }
                let formula: Option<Box<str>> = f.and_then(|f| match f.text().filter(|f| !f.is_empty()) {
                    Some(own) => Some(unmarked(own).into()),
                    None => {
                        let Some((from, first)) = shared.get(f.attribute("si")?) else {
                            out.fixed = Some(format!("This sheet has a formula Pier cannot read: {IN_EXCEL}"));
                            return None;
                        };
                        Some(unmarked(&moved(first, r as isize - from.0 as isize, at as isize - from.1 as isize)).into())
                    }
                });
                let look: u32 = c.attribute("s").and_then(|s| s.parse().ok()).unwrap_or(0);
                if value == Value::Empty && formula.is_none() && looks.get(look as usize).is_none_or(|l| l.fill.is_none()) {
                    out.blanks.push(((r, at), look));
                    continue;
                }
                if at >= cells.len() {
                    // Its place and those before it.
                    if at + 1 - cells.len() > *room {
                        return false;
                    }
                    *room -= at + 1 - cells.len();
                    cells.resize_with(at + 1, Cell::default);
                }
                let format = looks.get(look as usize).map_or("General", |l| l.format.as_str());
                let text = shown(&value, format, mac);
                // One long text named by many cells.
                match room.checked_sub(text.len() / LETTERS) {
                    Some(left) => *room = left,
                    None => return false,
                }
                cells[at] = Cell { text, value, formula, look, ..Default::default() };
            }
            if cells.is_empty() {
                continue;
            }
            if r >= out.rows.len() {
                if r - out.rows.len() > *room {
                    return false;
                }
                *room -= r - out.rows.len();
                out.rows.resize_with(r + 1, Vec::new);
            }
            out.rows[r] = cells;
        }
    }
    true
}

/// The value of each formula the file gives none for (made by a program, never opened in Excel).
fn calculate(book: &mut Book, mac: bool, room: &mut usize) {
    let mut found = vec![];
    for (s, sheet) in book.sheets.iter().enumerate() {
        for (r, row) in sheet.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if cell.value == Value::Empty && cell.formula.is_some() {
                    found.push((s, r, c));
                }
            }
        }
    }
    if found.is_empty() {
        return;
    }
    let mut known = Known { values: HashMap::new(), left: READS };
    found.iter().for_each(|&at| drop(value_at(book, at, &mut known, 0)));
    // What was too deep the first time is not any more: the cells it reads are known.
    known.values.retain(|_, v| v.is_some());
    let values: Vec<_> = found.iter().map(|&at| (at, value_at(book, at, &mut known, 0))).collect();
    for ((s, r, c), mut value) in values {
        let long = if let Some(Value::Text(t)) = &value { t.len() / LETTERS } else { 0 };
        match room.checked_sub(long) {
            Some(left) => *room = left,
            None => (value, book.cut) = (None, true),
        }
        let look = book.sheets[s].rows[r][c].look as usize;
        let format = book.looks.get(look).map_or("General", |l| l.format.as_str());
        let text = value.as_ref().map(|v| shown(v, format, mac));
        let cell = &mut book.sheets[s].rows[r][c];
        cell.state = if value.is_some() { State::Known } else { State::Unknown };
        cell.text = text.unwrap_or_else(|| format!("={}", cell.formula.as_deref().unwrap_or_default()));
        cell.value = value.unwrap_or_default();
    }
}

// ------------------------------------------------------------------------------------------------------ how a value shows

fn shown(value: &Value, format: &str, mac: bool) -> String {
    match value {
        Value::Empty => String::new(),
        Value::Text(t) => t.clone(),
        Value::Yes(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Value::Error(e) => e.clone(),
        Value::Number(n) => number(*n, format, mac),
    }
}

/// `n` in Excel's `format`.
fn number(n: f64, format: &str, mac: bool) -> String {
    let parts: Vec<&str> = format.split(';').collect();
    let holds = |part: &&&str| match condition(part) {
        Some(("<=", to)) => n <= to,
        Some((">=", to)) => n >= to,
        Some(("<>", to)) => n != to,
        Some(("<", to)) => n < to,
        Some((">", to)) => n > to,
        Some((_, to)) => n == to,
        None => false,
    };
    let (part, n, own_sign) = match parts.len() {
        _ if parts.iter().any(|p| condition(p).is_some()) => {
            let part = parts.iter().find(holds).or_else(|| parts.iter().find(|p| condition(p).is_none()));
            (part.copied().unwrap_or("General"), n, false)
        }
        0 | 1 => (parts.first().copied().unwrap_or(""), n, false),
        _ if n < 0.0 => (parts[1], -n, true),
        3.. if n == 0.0 => (parts[2], n, false),
        _ => (parts[0], n, false),
    };
    // What is written as it is, and the places of the digits (from the first to the last).
    let (mut before, mut after, mut digits) = (String::new(), String::new(), String::new());
    let mut letters = String::new();
    let mut lasts = false; // hours past a day: `[h]:mm`
    let mut as_is = false; // `General` among other words
    let mut percent = 0;
    let mut chars = part.chars().peekable();
    while let Some(c) = chars.next() {
        let out = if digits.is_empty() { &mut before } else { &mut after };
        match c {
            '"' => {
                for c in chars.by_ref().take_while(|c| *c != '"') {
                    out.push(c);
                    letters.push('\u{1}');
                    letters.push(c);
                }
            }
            '\\' => {
                out.extend(chars.peek());
                letters.push('\u{1}');
                letters.extend(chars.next());
            }
            // The room of a letter, or a letter that fills the cell.
            '_' | '*' => drop(chars.next()),
            '[' => {
                let inner: String = chars.by_ref().take_while(|c| *c != ']').collect();
                if let Some(money) = inner.strip_prefix('$') {
                    out.push_str(money.split('-').next().unwrap_or_default());
                } else if matches!(inner.to_lowercase().as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    letters.push_str(&inner);
                    lasts = true;
                }
            }
            'G' | 'g' if chars.clone().take(6).collect::<String>().eq_ignore_ascii_case("eneral") => {
                chars.nth(5);
                as_is = true;
                digits.push('0');
            }
            '0' | '#' | '?' | '.' | ',' => digits.push(c),
            '%' => {
                percent += 1;
                out.push('%');
            }
            c => {
                out.push(c);
                letters.push(c);
            }
        }
    }
    let mut plain = String::new();
    let mut skip = false;
    for c in letters.chars() {
        if !std::mem::replace(&mut skip, c == '\u{1}') && c != '\u{1}' {
            plain.push(c.to_ascii_lowercase());
        }
    }
    if part.trim().eq_ignore_ascii_case("general") || part.is_empty() && !own_sign || plain.contains('@') {
        return general(if own_sign { -n } else { n });
    }
    if plain.contains(['y', 'd', 'h', 's']) || (plain.contains('m') && digits.is_empty()) {
        return date(n + if mac && !lasts { 1462.0 } else { 0.0 }, part);
    }
    if digits.is_empty() {
        return format!("{before}{after}");
    }
    if as_is {
        return format!("{}{before}{}{after}", if n < 0.0 { "-" } else { "" }, general(n.abs())).trim().to_owned();
    }
    if plain.contains('e') && part.contains(['+', '-']) {
        return format!("{n:.2e}");
    }
    let mut n = n * 100f64.powi(percent);
    // Commas after the last digit divide by a thousand each.
    let whole = digits.trim_end_matches(',');
    n /= 1000f64.powi((digits.len() - whole.len()) as i32);
    let (left, right) = whole.split_once('.').unwrap_or((whole, ""));
    let (most, least) = (right.len().min(15), right.matches('0').count());
    // Half goes up, as in the decimals one reads: 1.005 is a hair under itself.
    let k = 10f64.powi(most as i32);
    let size = if n.abs() * k < 1e15 { (n.abs() * k * (1.0 + 1e-15)).round() / k } else { n.abs() };
    let mut text = format!("{size:.most$}");
    if let Some(point) = text.find('.') {
        while text.len() - point - 1 > least && text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    let (whole, rest) = text.split_at(text.find('.').unwrap_or(text.len()));
    let mut whole = whole.to_owned();
    let wanted = left.matches('0').count();
    // `#` and `?` show no 0.
    if wanted == 0 && whole == "0" {
        whole.clear();
    }
    while whole.len() < wanted {
        whole.insert(0, '0');
    }
    if left.contains(',') {
        let mut at = whole.len();
        while at > 3 {
            at -= 3;
            whole.insert(at, ',');
        }
    }
    let minus = if n < 0.0 && text.contains(|c: char| c.is_ascii_digit() && c != '0') { "-" } else { "" };
    format!("{minus}{before}{whole}{rest}{after}").trim().to_owned()
}

/// When a part of a format is for some numbers only: `[>=1000]`.
fn condition(part: &str) -> Option<(&'static str, f64)> {
    let inner = part.trim_start().strip_prefix('[')?.split(']').next()?;
    let sign = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|s| inner.starts_with(s))?;
    Some((sign, inner[sign.len()..].trim().parse().ok()?))
}

/// `n` with the digits it needs, eleven at most, as Excel does.
fn general(n: f64) -> String {
    if n != 0.0 && !(1e-9..1e15).contains(&n.abs()) {
        return format!("{n:e}");
    }
    let whole = n.abs().max(1.0).log10() as usize + 1;
    let text = format!("{n:.*}", 10usize.saturating_sub(whole).max(if n.abs() < 1.0 { 9 } else { 0 }));
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0".into() } else { text.to_owned() }
}

/// The year, month and day of a day counted as Excel does.
pub(crate) fn civil(serial: i64) -> (i64, u32, u32) {
    // Excel believes there was a February 29 in 1900.
    let days = serial - 25569 + i64::from(serial < 60) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

/// The day Excel counts for a date, if there is one.
pub(crate) fn serial(year: i64, month: u32, day: u32) -> Option<i64> {
    let y = year - i64::from(month <= 2);
    let doy = (153 * (i64::from(month) + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let yoe = y.rem_euclid(400);
    let n = y.div_euclid(400) * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468 + 25569;
    (n > 60 && civil(n) == (year, month, day)).then_some(n)
}

pub(crate) fn date(n: f64, format: &str) -> String {
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Saturday", "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday"];
    if !(0.0..3e6).contains(&n) {
        return general(n);
    }
    let seconds = (n.fract() * 86400.0).round() as i64;
    let day = n.trunc() as i64 + seconds / 86400;
    let seconds = seconds % 86400;
    let (y, m, d) = civil(day);
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let half = format.to_lowercase().contains("am/pm") || format.to_lowercase().contains("a/p");
    let shown_hour = if half { (hour + 11) % 12 + 1 } else { hour };
    let mut out = String::new();
    let chars: Vec<char> = format.chars().collect();
    let mut i = 0;
    let mut after_hour = false;
    while i < chars.len() {
        let c = chars[i].to_ascii_lowercase();
        let run = chars[i..].iter().take_while(|x| x.to_ascii_lowercase() == c).count();
        let two = |n: i64| if run > 1 { format!("{n:02}") } else { n.to_string() };
        match c {
            'y' => out.push_str(&if run > 2 { y.to_string() } else { format!("{:02}", y % 100) }),
            'd' => out.push_str(&match run {
                1 | 2 => two(d.into()),
                3 => DAYS[day.rem_euclid(7) as usize][..3].into(),
                _ => DAYS[day.rem_euclid(7) as usize].into(),
            }),
            'h' => {
                out.push_str(&two(shown_hour));
                after_hour = true;
            }
            's' => out.push_str(&two(second)),
            // Minutes after the hours, or before the seconds; else the month.
            'm' if after_hour
                || chars[i + run..].iter().find(|x| x.is_ascii_alphabetic()).is_some_and(|x| x.eq_ignore_ascii_case(&'s')) =>
            {
                out.push_str(&two(minute));
                after_hour = false;
            }
            'm' => out.push_str(&match run {
                1 | 2 => two(m.into()),
                3 => MONTHS[m as usize - 1][..3].into(),
                _ => MONTHS[m as usize - 1].into(),
            }),
            'a' if half => {
                out.push_str(if hour < 12 { "AM" } else { "PM" });
                i += if chars[i..].iter().collect::<String>().to_lowercase().starts_with("am/pm") { 5 } else { 3 };
                continue;
            }
            '[' => {
                let end = chars[i..].iter().position(|c| *c == ']').map_or(chars.len(), |p| i + p);
                let inner: String = chars[i + 1..end].iter().collect::<String>().to_lowercase();
                // All the hours, more than a day of them too.
                let unit = match inner.trim_matches(inner.chars().next().unwrap_or(' ')) {
                    "" if inner.starts_with('h') => 3600,
                    "" if inner.starts_with('m') => 60,
                    "" if inner.starts_with('s') => 1,
                    _ => 0,
                };
                if unit > 0 {
                    out.push_str(&format!("{:01$}", (day * 86400 + seconds) / unit, inner.len()));
                    after_hour = unit == 3600;
                }
                i = end + 1;
                continue;
            }
            '"' => {
                let end = chars[i + 1..].iter().position(|c| *c == '"').map_or(chars.len(), |p| i + 1 + p);
                out.extend(&chars[i + 1..end]);
                i = end + 1;
                continue;
            }
            '\\' => {
                out.extend(chars.get(i + 1));
                i += 2;
                continue;
            }
            '_' | '*' => {
                i += 2;
                continue;
            }
            ';' | '@' => {}
            c => (0..run).for_each(|_| out.push(c)),
        }
        i += run;
    }
    out.trim().to_owned()
}

// --------------------------------------------------------------------------------------------------------------- formulas

type At = (usize, usize, usize);

/// The values worked out so far, and how many cells may still be read: each running total reads all those above it.
struct Known {
    values: HashMap<At, Option<Value>>,
    left: usize,
}

const READS: usize = 200_000_000;
/// How deep a formula goes, in its brackets and in the cells it reads: `super::roomy` has the room for it.
const DEPTH: u32 = 10_000;

/// The value of a cell; `None` for a formula with something Pier does not know.
fn value_at(book: &Book, at: At, known: &mut Known, depth: u32) -> Option<Value> {
    let Some(cell) = book.sheets[at.0].rows.get(at.1).and_then(|r| r.get(at.2)) else { return Some(Value::Empty) };
    if cell.state == State::Unknown {
        return None;
    }
    let is_open = cell.value == Value::Empty || cell.state == State::Due;
    let Some(formula) = cell.formula.as_deref().filter(|_| is_open) else { return Some(cell.value.clone()) };
    if let Some(value) = known.values.get(&at) {
        return value.clone();
    }
    if depth > DEPTH {
        return None;
    }
    known.values.insert(at, None); // a formula that leads to itself has no value
    let tokens = tokens(formula)?;
    let mut sum = Sum { book, sheet: at.0, tokens, at: 0, known, depth, past: 0, uneven: false };
    let value = sum.compare().filter(|_| sum.at == sum.tokens.len()).and_then(|mut v| if v.len() == 1 { v.pop() } else { None });
    let value = value.map(|v| match v {
        Value::Number(n) if !n.is_finite() => Value::Error("#NUM!".into()),
        // `=A1`, and nothing in A1.
        Value::Empty => Value::Number(0.0),
        v => v,
    });
    known.values.insert(at, value.clone());
    value
}

/// What a formula reads once its cell is no more.
const GONE: &str = "#REF!";

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Text(String),
    /// A cell, a function, a sheet.
    Name(String),
    Sign(&'static str),
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    const SIGNS: [&str; 17] = ["<=", ">=", "<>", "=", "<", ">", "+", "-", "*", "/", "^", "&", "%", "(", ")", ":", "!"];
    let mut out = vec![];
    let mut rest = text.trim_start_matches('=').trim_start();
    while let Some(c) = rest.chars().next() {
        let used = if c == '"' || c == '\'' {
            // Twice, it is one of its letters.
            let mut end = rest[1..].find(c)? + 1;
            while rest[end + 1..].starts_with(c) {
                end += rest[end + 2..].find(c)? + 2;
            }
            let text = rest[1..end].replace(&format!("{c}{c}"), &c.to_string());
            out.push(if c == '"' { Token::Text(text) } else { Token::Name(text) });
            end + 1
        } else if c.is_ascii_digit() || c == '.' {
            let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
            out.push(Token::Number(rest[..end].parse().ok()?));
            end
        } else if rest.starts_with(GONE) {
            out.push(Token::Name(GONE.into()));
            GONE.len()
        } else if c.is_alphabetic() || c == '$' || c == '_' {
            let end = rest.find(|c: char| !c.is_alphanumeric() && !matches!(c, '$' | '_' | '.')).unwrap_or(rest.len());
            out.push(Token::Name(rest[..end].to_owned()));
            end
        } else if matches!(c, ',' | ';') {
            out.push(Token::Sign(","));
            1
        } else {
            let sign = SIGNS.iter().find(|s| rest.starts_with(**s))?;
            out.push(Token::Sign(sign));
            sign.len()
        };
        rest = rest[used..].trim_start();
    }
    Some(out)
}

/// A formula being worked out. Each step gives the values of what it read: many for a range.
struct Sum<'a, 'k> {
    book: &'a Book,
    sheet: usize,
    tokens: Vec<Token>,
    at: usize,
    known: &'k mut Known,
    depth: u32,
    /// How many cells of the ranges read are past the last ones of the sheet: empty, and not in the values.
    past: usize,
    /// Whether a row of a range was shorter than the others: its values are not in line with those of another range.
    uneven: bool,
}

fn num(values: &[Value]) -> Option<f64> {
    match values {
        [Value::Number(n)] => Some(*n),
        [Value::Empty] => Some(0.0),
        [Value::Yes(b)] => Some(f64::from(u8::from(*b))),
        [Value::Text(t)] => t.trim().parse().ok(),
        _ => None,
    }
}

fn error_in(left: &[Value], right: &[Value]) -> Option<Vec<Value>> {
    left.iter().chain(right).find(|v| matches!(v, Value::Error(_))).map(|e| vec![e.clone()])
}

/// `f` of two numbers; an error in one is what it gives, and so does a word.
fn math(left: &[Value], right: &[Value], f: impl Fn(f64, f64) -> Value) -> Option<Vec<Value>> {
    let ([a], [b]) = (left, right) else { return None };
    if let Some(error) = error_in(left, right) {
        return Some(error);
    }
    Some(vec![match (num(left), num(right)) {
        (Some(a), Some(b)) => f(a, b),
        // Excel may read a number in it, or a date.
        _ if [a, b].iter().any(|v| matches!(v, Value::Text(t) if t.contains(|c: char| c.is_ascii_digit()))) => return None,
        _ => Value::Error("#VALUE!".into()),
    }])
}

fn near(a: f64, b: f64) -> Option<std::cmp::Ordering> {
    if (a - b).abs() <= 1e-15 * a.abs().max(b.abs()) { Some(std::cmp::Ordering::Equal) } else { a.partial_cmp(&b) }
}

/// Whether `text` is as `like`, in which `*` stands for any letters and `?` for one.
fn is_like(text: &str, like: &str) -> bool {
    let (text, like): (Vec<char>, Vec<char>) = (text.to_lowercase().chars().collect(), like.to_lowercase().chars().collect());
    let (mut t, mut l) = (0, 0);
    let mut star = None;
    while t < text.len() {
        if like.get(l) == Some(&'*') {
            star = Some((l, t));
            l += 1;
        } else if like.get(l).is_some_and(|c| *c == '?' || *c == text[t]) {
            (t, l) = (t + 1, l + 1);
        } else if let Some((at, from)) = star {
            star = Some((at, from + 1));
            (t, l) = (from + 1, at + 1);
        } else {
            return false;
        }
    }
    like[l..].iter().all(|c| *c == '*')
}

fn word(value: &Value) -> String {
    shown(value, "General", false)
}

/// A value among words: a number has 15 digits there, more than a cell shows.
fn joined(value: &Value) -> String {
    match value {
        Value::Number(n) if (1e-9..1e15).contains(&n.abs()) => {
            format!("{n:.14e}").parse::<f64>().map_or_else(|_| word(value), |n| n.to_string())
        }
        _ => word(value),
    }
}

impl Sum<'_, '_> {
    fn sign(&mut self, wanted: &[&'static str]) -> Option<&'static str> {
        match self.tokens.get(self.at) {
            Some(Token::Sign(s)) if wanted.contains(s) => {
                self.at += 1;
                Some(s)
            }
            _ => None,
        }
    }

    /// `step`, one level deeper.
    fn deeper(&mut self, step: impl FnOnce(&mut Self) -> Option<Vec<Value>>) -> Option<Vec<Value>> {
        if self.depth > DEPTH {
            return None;
        }
        self.depth += 1;
        let out = step(self);
        self.depth -= 1;
        out
    }

    fn compare(&mut self) -> Option<Vec<Value>> {
        self.deeper(Self::compared)
    }

    fn compared(&mut self) -> Option<Vec<Value>> {
        let mut left = self.join()?;
        while let Some(sign) = self.sign(&["<=", ">=", "<>", "=", "<", ">"]) {
            let right = self.join()?;
            if left.len() != 1 || right.len() != 1 {
                return None;
            }
            if let Some(error) = error_in(&left, &right) {
                left = error;
                continue;
            }
            let is_text = |v: &[Value]| matches!(v, [Value::Text(_)]);
            let order = match (num(&left), num(&right)) {
                // As Excel, on 15 digits: 0.1 + 0.2 is 0.3.
                (Some(a), Some(b)) if !is_text(&left) && !is_text(&right) => near(a, b)?,
                // A number comes before any word.
                (Some(_), _) if !is_text(&left) && left[0] != Value::Empty => std::cmp::Ordering::Less,
                (_, Some(_)) if !is_text(&right) && right[0] != Value::Empty => std::cmp::Ordering::Greater,
                _ => word(left.first()?).to_lowercase().cmp(&word(right.first()?).to_lowercase()),
            };
            left = vec![Value::Yes(match sign {
                "<=" => order.is_le(),
                ">=" => order.is_ge(),
                "<>" => order.is_ne(),
                "=" => order.is_eq(),
                "<" => order.is_lt(),
                _ => order.is_gt(),
            })];
        }
        Some(left)
    }

    fn join(&mut self) -> Option<Vec<Value>> {
        let mut left = self.add()?;
        while self.sign(&["&"]).is_some() {
            let right = self.add()?;
            if left.len() != 1 || right.len() != 1 {
                return None;
            }
            if let Some(error) = error_in(&left, &right) {
                left = error;
                continue;
            }
            let text = joined(left.first()?) + &joined(right.first()?);
            left = vec![if text.len() > CELL { Value::Error("#VALUE!".into()) } else { Value::Text(text) }];
        }
        Some(left)
    }

    fn add(&mut self) -> Option<Vec<Value>> {
        let mut left = self.times()?;
        while let Some(sign) = self.sign(&["+", "-"]) {
            left = math(&left, &self.times()?, |a, b| Value::Number(if sign == "+" { a + b } else { a - b }))?;
        }
        Some(left)
    }

    fn times(&mut self) -> Option<Vec<Value>> {
        let mut left = self.power()?;
        while let Some(sign) = self.sign(&["*", "/"]) {
            left = math(&left, &self.power()?, |a, b| match sign {
                "*" => Value::Number(a * b),
                _ if b == 0.0 => Value::Error("#DIV/0!".into()),
                _ => Value::Number(a / b),
            })?;
        }
        Some(left)
    }

    fn power(&mut self) -> Option<Vec<Value>> {
        self.deeper(Self::powered)
    }

    fn powered(&mut self) -> Option<Vec<Value>> {
        // As Excel: from left to right, 2^3^2 is 64.
        let mut left = self.signed()?;
        while self.sign(&["^"]).is_some() {
            left = math(&left, &self.signed()?, |a, b| Value::Number(a.powf(b)))?;
        }
        Some(left)
    }

    /// One value with its sign, which Excel takes before `^`: -2^2 is 4.
    fn signed(&mut self) -> Option<Vec<Value>> {
        let mut minus = false;
        while let Some(sign) = self.sign(&["-", "+"]) {
            minus ^= sign == "-";
        }
        let mut out = self.one()?;
        while self.sign(&["%"]).is_some() {
            out = math(&out, &[Value::Number(100.0)], |a, b| Value::Number(a / b))?;
        }
        if minus {
            out = math(&out, &[Value::Empty], |a, _| Value::Number(-a))?;
        }
        Some(out)
    }

    fn one(&mut self) -> Option<Vec<Value>> {
        self.at += 1;
        match self.tokens.get(self.at - 1)?.clone() {
            Token::Number(n) => Some(vec![Value::Number(n)]),
            Token::Text(t) => Some(vec![Value::Text(t)]),
            Token::Sign("(") => {
                let value = self.compare()?;
                self.sign(&[")"])?;
                Some(value)
            }
            Token::Sign(_) => None,
            Token::Name(name) => {
                if self.sign(&["("]).is_some() {
                    return self.function(&name.to_uppercase());
                }
                let (mut sheet, mut first) = (self.sheet, name);
                if self.sign(&["!"]).is_some() {
                    sheet = self.book.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(&first))?;
                    let Some(Token::Name(cell)) = self.tokens.get(self.at).cloned() else { return None };
                    self.at += 1;
                    first = cell;
                }
                match first.to_uppercase().as_str() {
                    "TRUE" => return Some(vec![Value::Yes(true)]),
                    "FALSE" => return Some(vec![Value::Yes(false)]),
                    GONE => return Some(vec![Value::Error(GONE.into())]),
                    _ => {}
                }
                let (from, to) = if self.sign(&[":"]).is_some() {
                    let Some(Token::Name(last)) = self.tokens.get(self.at).cloned() else { return None };
                    self.at += 1;
                    range(&first, &last)?
                } else {
                    (place(&first)?, place(&first)?)
                };
                // Its rows are not all here.
                if self.book.sheets[sheet].cut && to.0 >= self.book.sheets[sheet].rows.len() {
                    return None;
                }
                let mut out = vec![];
                // What is past the sheet's end is empty.
                let end = to.0.min(self.book.sheets[sheet].rows.len().max(from.0 + 1) - 1);
                for r in from.0..=end {
                    let width = self.book.sheets[sheet].rows.get(r).map_or(0, Vec::len).max(from.1 + 1);
                    self.uneven |= width <= to.1;
                    for c in from.1..=to.1.min(width - 1) {
                        self.known.left = self.known.left.checked_sub(1)?;
                        out.push(value_at(self.book, (sheet, r, c), self.known, self.depth + 1)?);
                    }
                }
                self.past += (to.0 - from.0 + 1) * (to.1 - from.1 + 1) - out.len();
                Some(out)
            }
        }
    }

    fn function(&mut self, name: &str) -> Option<Vec<Value>> {
        let mut args: Vec<Vec<Value>> = vec![];
        let (before, mut past) = (self.past, 0);
        if self.sign(&[")"]).is_none() {
            loop {
                args.push(self.compare()?);
                if args.len() == 1 {
                    past = self.past - before;
                }
                if self.sign(&[")"]).is_some() {
                    break;
                }
                self.sign(&[","])?;
            }
        }
        let all = || args.iter().flatten();
        let error = all().find(|v| matches!(v, Value::Error(_))).cloned();
        if let Some(error) = error.filter(|_| !matches!(name, "IF" | "IFERROR" | "COUNT" | "COUNTA" | "COUNTIF" | "SUMIF")) {
            return Some(vec![error]);
        }
        // One answer for each cell of a range: left to Excel.
        let one = match name {
            "COUNTIF" | "SUMIF" => args.get(1),
            "IFERROR" => args.first(),
            _ => None,
        };
        if one.is_some_and(|a| a.len() != 1) {
            return None;
        }
        let numbers: Vec<f64> = all().filter_map(|v| if let Value::Number(n) = v { Some(*n) } else { None }).collect();
        let arg = |i: usize| args.get(i).and_then(|a| num(a));
        // Whether a value is what `SUMIF` and `COUNTIF` ask for: `"yes"`, `">10"`.
        // Dates, percentages and amounts are read as in a cell.
        let wanted = |value: &Value, test: &Value| {
            let said = word(test);
            let sign = ["<=", ">=", "<>", "=", "<", ">"].into_iter().find(|s| said.starts_with(s)).unwrap_or("");
            let to = &said[sign.len()..];
            let number = match test {
                Value::Number(n) => Some(*n),
                _ => {
                    if let Value::Number(n) = typed(to).0 {
                        Some(n)
                    } else {
                        None
                    }
                }
            };
            let order = match (value, number) {
                (Value::Number(a), Some(b)) => near(*a, b),
                (_, Some(_)) | (Value::Number(_) | Value::Error(_), None) => None,
                (Value::Text(t), None) if to.contains(['*', '?']) && matches!(sign, "" | "=" | "<>") => {
                    is_like(t, to).then_some(std::cmp::Ordering::Equal)
                }
                _ => Some(word(value).to_lowercase().cmp(&to.to_lowercase())),
            };
            match (sign, order) {
                ("<>", order) => order.is_none_or(|o| o.is_ne()),
                (_, None) => false,
                ("<=", Some(o)) => o.is_le(),
                (">=", Some(o)) => o.is_ge(),
                ("<", Some(o)) => o.is_lt(),
                (">", Some(o)) => o.is_gt(),
                (_, Some(o)) => o.is_eq(),
            }
        };
        let n = match name {
            "SUM" => numbers.iter().sum(),
            "AVERAGE" if numbers.is_empty() => return Some(vec![Value::Error("#DIV/0!".into())]),
            "AVERAGE" => numbers.iter().sum::<f64>() / numbers.len() as f64,
            "MIN" => numbers.iter().copied().reduce(f64::min).unwrap_or(0.0),
            "MAX" => numbers.iter().copied().reduce(f64::max).unwrap_or(0.0),
            "COUNT" => numbers.len() as f64,
            "COUNTA" => all().filter(|v| **v != Value::Empty).count() as f64,
            "ABS" => arg(0)?.abs(),
            "ROUND" => {
                let k = 10f64.powf(arg(1)?);
                let n = arg(0)? * k;
                // 1.005 is a hair under itself: Excel rounds it up.
                (n + n.signum() * 1e-9).round() / k
            }
            "IF" => {
                let test = args.first()?;
                if matches!(test[..], [Value::Error(_)]) {
                    return Some(test.clone());
                }
                let yes = num(test)? != 0.0;
                return Some(args.get(if yes { 1 } else { 2 }).cloned().unwrap_or(vec![Value::Yes(false)]));
            }
            "IFERROR" => return args.get(usize::from(matches!(args.first()?.first()?, Value::Error(_)))).cloned(),
            // `~*` is a star itself, and an error as the test is that error: left to Excel.
            "COUNTIF" | "SUMIF" if matches!(args.get(1)?.first()?, Value::Error(_)) || word(args.get(1)?.first()?).contains('~') => {
                return None;
            }
            "COUNTIF" => {
                let test = args.get(1)?.first()?;
                let past = if wanted(&Value::Empty, test) { past } else { 0 };
                (args[0].iter().filter(|v| wanted(v, test)).count() + past) as f64
            }
            "SUMIF" => {
                let from = args.get(2).unwrap_or(args.first()?);
                let test = args.get(1)?.first()?;
                // Amounts beside cells past the end of the first range, or not in line with it.
                if self.uneven || args[0].len() < from.len() && wanted(&Value::Empty, test) {
                    return None;
                }
                let kept = || args[0].iter().zip(from).filter(|(v, _)| wanted(v, test)).map(|(_, n)| n);
                if let Some(error) = kept().find(|v| matches!(v, Value::Error(_))) {
                    return Some(vec![error.clone()]);
                }
                kept().filter_map(|v| if let Value::Number(n) = v { Some(*n) } else { None }).sum()
            }
            _ => return None,
        };
        Some(vec![Value::Number(n)])
    }
}

// ----------------------------------------------------------------------------------------------------------------- making

/// The rows of a CSV text, its values between commas, semicolons or tabs.
pub fn csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let head = text.lines().next().unwrap_or_default();
    split(text, [',', ';', '\t'].into_iter().max_by_key(|s| (head.matches(*s).count(), *s == ',')).unwrap_or(','))
}

/// The same, its values between `by`: what Excel copies has tabs.
pub fn split(text: &str, by: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted || cell.trim().is_empty() => quoted = !quoted,
            c if quoted => cell.push(c),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            // Commas between the arguments of a formula written without quotes.
            c if c == by && cell.trim_start().starts_with('=') && cell.matches('(').count() > cell.matches(')').count() => cell.push(c),
            c if c == by => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// The sheets of `text`: a heading names one, its table or its `csv` block fills it.
fn sheets(text: &str, left: &mut Vec<String>) -> Vec<(String, Vec<Vec<String>>)> {
    let mut out: Vec<(String, Vec<Vec<String>>)> = vec![];
    let mut fence: Option<String> = None;
    let mut others = 0;
    let add = |out: &mut Vec<(String, Vec<Vec<String>>)>, rows: Vec<Vec<String>>| {
        if out.is_empty() {
            out.push((String::new(), vec![]));
        }
        out.last_mut().unwrap().1.extend(rows);
    };
    for line in text.lines() {
        let start = line.trim_start();
        if start.starts_with("```") {
            match fence.take() {
                Some(block) => add(&mut out, csv(&block)),
                None => fence = Some(String::new()),
            }
        } else if let Some(block) = &mut fence {
            block.push_str(line);
            block.push('\n');
        } else if start.starts_with('#') {
            out.push((start.trim_matches(['#', ' ']).to_owned(), vec![]));
        } else if start.starts_with('|') {
            // One bar at each end: `||7|` starts with an empty cell.
            let row = start.replace("\\|", "\u{1}");
            let row = row.trim_end();
            let row = row.strip_prefix('|').unwrap_or(row);
            let row: Vec<String> = row.strip_suffix('|').unwrap_or(row).split('|').map(|c| c.trim().replace('\u{1}', "|")).collect();
            if !row.iter().all(|c| !c.is_empty() && c.chars().all(|c| matches!(c, '-' | ':'))) {
                add(&mut out, vec![row]);
            }
        } else {
            others += usize::from(!start.is_empty());
        }
    }
    if let Some(block) = fence {
        add(&mut out, csv(&block));
    }
    if others > 0 {
        left.push(format!("{others} lines outside a table or a csv block"));
    }
    // A title above the first sheet names none.
    out.retain(|(_, rows)| !rows.is_empty());
    out
}

/// What a cell written as `text` holds, and its format: every digit written shows.
fn typed(text: &str) -> (Value, String) {
    let text = text.trim();
    // A number as a person writes one: 007 is a word, and so is what is too long for Excel, which keeps 15 digits.
    let plain = |t: &str| {
        let digits = t.strip_prefix('-').unwrap_or(t);
        let whole = digits.split('.').next().unwrap_or_default();
        let fits = (1..=15).contains(&whole.len()) && (whole == "0" || !whole.starts_with('0'));
        t.parse::<f64>().ok().filter(|_| fits && digits.chars().all(|c| c.is_ascii_digit() || c == '.'))
    };
    let decimals = |t: &str, least: usize| match t.split_once('.') {
        Some((_, cents)) => format!(".{}", "0".repeat(cents.len().clamp(least, 10))),
        None => String::new(),
    };
    if text.is_empty() {
        return (Value::Empty, String::new());
    }
    if let Some(n) = plain(text) {
        // Excel writes a long one 3.76E+12.
        let long = !text.contains('.') && text.trim_start_matches('-').len() > 11;
        return (Value::Number(n), if long { "0".into() } else { String::new() });
    }
    if let Some((t, n)) = text.strip_suffix('%').and_then(|t| Some((t.trim(), plain(t.trim())?))) {
        return (Value::Number(n / 100.0), format!("0{}%", decimals(t, 1)));
    }
    let day: Vec<&str> = text.split('-').collect();
    if let [y, m, d] = day[..]
        && (y.len(), m.len(), d.len()) == (4, 2, 2)
        && let (Ok(y), Ok(m), Ok(d)) = (y.parse(), m.parse(), d.parse())
        && let Some(n) = serial(y, m, d)
    {
        return (Value::Number(n as f64), "yyyy-mm-dd".into());
    }
    if let Some(sign) = ['€', '$', '£'].into_iter().find(|s| text.contains(*s)) {
        let bare: String = text.chars().filter(|c| *c != sign && !c.is_whitespace()).collect();
        // `1.234,50` or `1,234.50`: the last one is the decimal one. Alone, a comma is, unless three digits follow it.
        let bare = match (bare.rfind(','), bare.rfind('.')) {
            (Some(c), Some(p)) if c > p => bare.replace('.', "").replacen(',', ".", 1),
            (Some(c), None) if bare.len() - c != 4 || bare.starts_with("0,") => bare.replacen(',', ".", 1),
            // `1.500 €` is 1500 for one, 1.5 for another: left as words, and said.
            (None, Some(p)) if sign == '€' && bare.len() - p == 4 && !bare.trim_start_matches('-').starts_with("0.") => String::new(),
            _ => bare.replace(',', ""),
        };
        if let Some(n) = plain(&bare) {
            let digits = format!("#,##0{}", decimals(&bare, 2));
            return (Value::Number(n), if sign == '€' { format!("{digits}\" €\"") } else { format!("\"{sign}\"{digits}") });
        }
    }
    // 1,234.50
    let (whole, cents) = text.split_once('.').unwrap_or((text, ""));
    let mut groups = whole.trim_start_matches('-').split(',');
    let first = groups.next().unwrap_or_default();
    if whole.contains(',')
        && (1..=3).contains(&first.len())
        && groups.all(|g| g.len() == 3)
        && !cents.contains(',')
        && let Some(n) = plain(&text.replace(',', ""))
    {
        return (Value::Number(n), format!("#,##0{}", decimals(text, 1)));
    }
    (Value::Text(text.to_owned()), String::new())
}

/// Words that a reader takes for a number: `2,50`, `1 234`, `($50)`, `1.500 €`; not a phone number, a date or an id.
fn is_almost_number(text: &str) -> bool {
    let signs = |c: char| c.is_whitespace() || "+-()%€$£".contains(c);
    let bare = text.trim_matches(signs);
    let groups: Vec<&str> = bare.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.')).collect();
    let digits = |g: &str| !g.is_empty() && g.chars().all(|c| c.is_ascii_digit());
    let (last, first) = (groups[groups.len() - 1], groups[0]);
    let middle = groups.len() < 3 || groups[1..groups.len() - 1].iter().all(|g| g.len() == 3);
    let whole = digits(first) && (first == "0" || !first.starts_with('0')) || first.is_empty() && groups.len() == 2;
    let end = groups.len() == 1 && bare.len() < text.len()
        || groups.len() > 1 && (last.len() == 3 || !bare[..bare.len() - last.len()].ends_with(char::is_whitespace));
    whole && middle && end && groups[1..].iter().all(|g| digits(g))
}

/// The functions of Excel, between bars: its name; before it `+` for one that came after 2007, which the file marks `_xlfn.`,
/// and `*` for one it marks `_xlfn._xlws.`; its French name when it has another; how many values it takes, least and most.
const FUNCTIONS: &str = "
ABS 1 1|SIGN SIGNE 1 1|SQRT RACINE 1 1|SQRTPI RACINE.PI 1 1|EXP 1 1|LN 1 1|LOG 1 2|LOG10 1 1|PI 0 0|RAND ALEA 0 0
RANDBETWEEN ALEA.ENTRE.BORNES 2 2|INT ENT 1 1|TRUNC TRONQUE 1 2|ROUND ARRONDI 2 2|ROUNDUP ARRONDI.SUP 2 2
ROUNDDOWN ARRONDI.INF 2 2|MROUND ARRONDI.AU.MULTIPLE 2 2|CEILING PLAFOND 2 2|FLOOR PLANCHER 2 2|EVEN PAIR 1 1|ODD IMPAIR 1 1
MOD 2 2|QUOTIENT 2 2|POWER PUISSANCE 2 2|PRODUCT PRODUIT 1 255|SUMPRODUCT SOMMEPROD 1 255|SUMSQ SOMME.CARRES 1 255
SUMX2MY2 SOMME.X2MY2 2 2|SUMX2PY2 SOMME.X2PY2 2 2|SUMXMY2 SOMME.XMY2 2 2|SERIESSUM SOMME.SERIES 4 4|GCD PGCD 1 255
LCM PPCM 1 255|FACT 1 1|FACTDOUBLE 1 1|COMBIN 2 2|PERMUT PERMUTATION 2 2|MULTINOMIAL MULTINOMIALE 1 255|SIN 1 1|COS 1 1
TAN 1 1|ASIN 1 1|ACOS 1 1|ATAN 1 1|ATAN2 2 2|SINH 1 1|COSH 1 1|TANH 1 1|ASINH 1 1|ACOSH 1 1|ATANH 1 1|DEGREES DEGRES 1 1
RADIANS 1 1|ROMAN ROMAIN 1 2|MMULT PRODUITMAT 2 2|MINVERSE INVERSEMAT 1 1|MDETERM DETERMAT 1 1|SUBTOTAL SOUS.TOTAL 2 255
+AGGREGATE AGREGAT 3 255|+CEILING.MATH PLAFOND.MATH 1 3|+FLOOR.MATH PLANCHER.MATH 1 3|+CEILING.PRECISE PLAFOND.PRECIS 1 2
+FLOOR.PRECISE PLANCHER.PRECIS 1 2|+ACOT 1 1|+ACOTH 1 1|+COT 1 1|+COTH 1 1|+CSC 1 1|+CSCH 1 1|+SEC 1 1|+SECH 1 1
+ARABIC CHIFFRE.ARABE 1 1|+BASE 2 3|+DECIMAL 2 2|+COMBINA 2 2|+MUNIT MATRICE.UNITAIRE 1 1|+BITAND BITET 2 2|+BITOR BITOU 2 2
+BITXOR BITOUEXCLUSIF 2 2|+BITLSHIFT BITDECALG 2 2|+BITRSHIFT BITDECALD 2 2
IF SI 2 3|IFERROR SIERREUR 2 2|+IFNA SI.NON.DISP 2 2|+IFS SI.CONDITIONS 2 254|+SWITCH SI.MULTIPLE 3 254|AND ET 1 255|OR OU 1 255
NOT NON 1 1|+XOR OUX 1 254|TRUE VRAI 0 0|FALSE FAUX 0 0
SUM SOMME 1 255|AVERAGE MOYENNE 1 255|AVERAGEA 1 255|COUNT NB 1 255|COUNTA NBVAL 1 255|COUNTBLANK NB.VIDE 1 1|COUNTIF NB.SI 2 2
COUNTIFS NB.SI.ENS 2 254|SUMIF SOMME.SI 2 3|SUMIFS SOMME.SI.ENS 3 255|AVERAGEIF MOYENNE.SI 2 3|AVERAGEIFS MOYENNE.SI.ENS 3 255
+MAXIFS MAX.SI.ENS 3 253|+MINIFS MIN.SI.ENS 3 253|MIN 1 255|MAX 1 255|MINA 1 255|MAXA 1 255|MEDIAN MEDIANE 1 255|MODE 1 255
+MODE.SNGL MODE.SIMPLE 1 254|+MODE.MULT MODE.MULTIPLE 1 254|LARGE GRANDE.VALEUR 2 2|SMALL PETITE.VALEUR 2 2|RANK RANG 2 3
+RANK.EQ EQUATION.RANG 2 3|+RANK.AVG MOYENNE.RANG 2 3|PERCENTILE CENTILE 2 2|+PERCENTILE.INC CENTILE.INCLURE 2 2
+PERCENTILE.EXC CENTILE.EXCLURE 2 2|QUARTILE 2 2|+QUARTILE.INC QUARTILE.INCLURE 2 2|+QUARTILE.EXC QUARTILE.EXCLURE 2 2
PERCENTRANK RANG.POURCENTAGE 2 3|+PERCENTRANK.INC RANG.POURCENTAGE.INCLURE 2 3|+PERCENTRANK.EXC RANG.POURCENTAGE.EXCLURE 2 3
STDEV ECARTYPE 1 255|STDEVP ECARTYPEP 1 255|STDEVA 1 255|STDEVPA 1 255|VAR 1 255|VARP 1 255|VARA 1 255|VARPA 1 255
+STDEV.S ECARTYPE.STANDARD 1 254|+STDEV.P ECARTYPE.PEARSON 1 254|+VAR.S 1 254|+VAR.P VAR.P.N 1 254
CORREL COEFFICIENT.CORRELATION 2 2|COVAR COVARIANCE 2 2|+COVARIANCE.P COVARIANCE.PEARSON 2 2|+COVARIANCE.S COVARIANCE.STANDARD 2 2
PEARSON 2 2|RSQ COEFFICIENT.DETERMINATION 2 2|SLOPE PENTE 2 2|INTERCEPT ORDONNEE.ORIGINE 2 2|STEYX ERREUR.TYPE.XY 2 2
FORECAST PREVISION 3 3|+FORECAST.LINEAR PREVISION.LINEAIRE 3 3|TREND TENDANCE 1 4|GROWTH CROISSANCE 1 4|LINEST DROITEREG 1 4
LOGEST LOGREG 1 4|FREQUENCY FREQUENCE 2 2|GEOMEAN MOYENNE.GEOMETRIQUE 1 255|HARMEAN MOYENNE.HARMONIQUE 1 255
TRIMMEAN MOYENNE.REDUITE 2 2|AVEDEV ECART.MOYEN 1 255|DEVSQ SOMME.CARRES.ECARTS 1 255|KURT KURTOSIS 1 255
SKEW COEFFICIENT.ASYMETRIE 1 255|+SKEW.P COEFFICIENT.ASYMETRIE.P 1 254|STANDARDIZE CENTREE.REDUITE 3 3|NORMDIST LOI.NORMALE 4 4
NORMINV LOI.NORMALE.INVERSE 3 3|NORMSDIST LOI.NORMALE.STANDARD 1 1|NORMSINV LOI.NORMALE.STANDARD.INVERSE 1 1
POISSON LOI.POISSON 3 3|BINOMDIST LOI.BINOMIALE 4 4|CONFIDENCE INTERVALLE.CONFIANCE 3 3|PROB PROBABILITE 3 4
+BETA.DIST 4 6|+BETA.INV 3 5|+BINOM.DIST 4 4|+BINOM.DIST.RANGE 3 4|+BINOM.INV 3 3|+CHISQ.DIST 3 3|+CHISQ.DIST.RT 2 2
+CHISQ.INV 2 2|+CHISQ.INV.RT 2 2|+CHISQ.TEST 2 2|+CONFIDENCE.NORM 3 3|+CONFIDENCE.T 3 3|+ERF.PRECISE 1 1|+ERFC.PRECISE 1 1
+EXPON.DIST 3 3|+F.DIST 4 4|+F.DIST.RT 3 3|+F.INV 3 3|+F.INV.RT 3 3|+F.TEST 2 2|+FORECAST.ETS 3 6|+FORECAST.ETS.CONFINT 3 7
+FORECAST.ETS.SEASONALITY 2 4|+FORECAST.ETS.STAT 3 6|+GAMMA 1 1|+GAMMA.DIST 4 4|+GAMMA.INV 3 3|+GAMMALN.PRECISE 1 1|+GAUSS 1 1
+HYPGEOM.DIST 5 5|+LOGNORM.DIST 4 4|+LOGNORM.INV 3 3|+NEGBINOM.DIST 4 4|+NORM.DIST LOI.NORMALE.N 4 4
+NORM.INV LOI.NORMALE.INVERSE.N 3 3|+NORM.S.DIST LOI.NORMALE.STANDARD.N 2 2|+NORM.S.INV LOI.NORMALE.STANDARD.INVERSE.N 1 1
+PERMUTATIONA 2 2|+PHI 1 1|+POISSON.DIST 3 3|+T.DIST 3 3|+T.DIST.2T 2 2|+T.DIST.RT 2 2|+T.INV 2 2|+T.INV.2T 2 2|+T.TEST 4 4
+WEIBULL.DIST 4 4|+Z.TEST 2 3
VLOOKUP RECHERCHEV 3 4|HLOOKUP RECHERCHEH 3 4|LOOKUP RECHERCHE 2 3|+XLOOKUP RECHERCHEX 3 6|MATCH EQUIV 2 3|+XMATCH EQUIVX 2 4
INDEX 2 4|OFFSET DECALER 3 5|INDIRECT 1 2|CHOOSE CHOISIR 2 255|ROW LIGNE 0 1|ROWS LIGNES 1 1|COLUMN COLONNE 0 1
COLUMNS COLONNES 1 1|ADDRESS ADRESSE 2 5|AREAS ZONES 1 1|TRANSPOSE 1 1|HYPERLINK LIEN_HYPERTEXTE 1 2
GETPIVOTDATA LIREDONNEESTABCROISDYNAMIQUE 2 254|+FORMULATEXT FORMULETEXTE 1 1
*FILTER FILTRE 2 3|*SORT TRIER 1 4|+SORTBY TRIERPAR 2 255|+UNIQUE 1 3|+SEQUENCE 1 4|+RANDARRAY TABLEAU.ALEAT 0 5
+TEXTSPLIT FRACTIONNER.TEXTE 2 6|+TEXTBEFORE TEXTE.AVANT 2 6|+TEXTAFTER TEXTE.APRES 2 6|+VSTACK ASSEMB.V 1 254
+HSTACK ASSEMB.H 1 254|+TAKE PRENDRE 2 3|+DROP EXCLURE 2 3|+CHOOSECOLS CHOISIRCOLS 2 254|+CHOOSEROWS CHOISIRLIGNES 2 254
+TOCOL DANSCOL 1 3|+TOROW DANSLIGNE 1 3|+WRAPCOLS ORGA.COLS 2 3|+WRAPROWS ORGA.LIGNES 2 3|+EXPAND ETENDRE 2 4
TODAY AUJOURDHUI 0 0|NOW MAINTENANT 0 0|DATE 3 3|TIME TEMPS 3 3|YEAR ANNEE 1 1|MONTH MOIS 1 1|DAY JOUR 1 1|HOUR HEURE 1 1
MINUTE 1 1|SECOND SECONDE 1 1|WEEKDAY JOURSEM 1 2|WEEKNUM NO.SEMAINE 1 2|+ISOWEEKNUM NO.SEMAINE.ISO 1 1|EOMONTH FIN.MOIS 2 2
EDATE MOIS.DECALER 2 2|NETWORKDAYS NB.JOURS.OUVRES 2 3|NETWORKDAYS.INTL NB.JOURS.OUVRES.INTL 2 4|WORKDAY SERIE.JOUR.OUVRE 2 3
WORKDAY.INTL SERIE.JOUR.OUVRE.INTL 2 4|DATEDIF 3 3|DATEVALUE DATEVAL 1 1|TIMEVALUE TEMPSVAL 1 1|YEARFRAC FRACTION.ANNEE 2 3
+DAYS JOURS 2 2|DAYS360 JOURS360 2 3
CONCATENATE CONCATENER 1 255|+CONCAT 1 254|+TEXTJOIN JOINDRE.TEXTE 3 254|LEFT GAUCHE 1 2|RIGHT DROITE 1 2|MID STXT 3 3
LEN NBCAR 1 1|FIND TROUVE 2 3|SEARCH CHERCHE 2 3|SUBSTITUTE SUBSTITUE 3 4|REPLACE REMPLACER 4 4|UPPER MAJUSCULE 1 1
LOWER MINUSCULE 1 1|PROPER NOMPROPRE 1 1|TRIM SUPPRESPACE 1 1|CLEAN EPURAGE 1 1|TEXT TEXTE 2 2|VALUE CNUM 1 1
+NUMBERVALUE VALEURNOMBRE 1 3|REPT 2 2|EXACT 2 2|CHAR CAR 1 1|CODE 1 1|+UNICHAR UNICAR 1 1|+UNICODE 1 1|T 1 1|N 1 1
FIXED CTXT 1 3|DOLLAR DEVISE 1 2|+WEBSERVICE SERVICEWEB 1 1|+FILTERXML FILTRE.XML 2 2
ISBLANK ESTVIDE 1 1|ISERROR ESTERREUR 1 1|ISERR ESTERR 1 1|ISNA ESTNA 1 1|ISNUMBER ESTNUM 1 1|ISTEXT ESTTEXTE 1 1
ISNONTEXT ESTNONTEXTE 1 1|ISLOGICAL ESTLOGIQUE 1 1|ISREF ESTREF 1 1|ISEVEN EST.PAIR 1 1|ISODD EST.IMPAIR 1 1
+ISFORMULA ESTFORMULE 1 1|NA 0 0|TYPE 1 1|ERROR.TYPE TYPE.ERREUR 1 1|CELL CELLULE 1 2|INFO INFORMATIONS 1 1|+SHEET FEUILLE 0 1
+SHEETS FEUILLES 0 1
PMT VPM 3 5|PV VA 3 5|FV VC 3 5|NPER NPM 3 5|RATE TAUX 3 6|IPMT INTPER 4 6|PPMT PRINCPER 4 6|NPV VAN 2 255|IRR TRI 1 2
XNPV VAN.PAIEMENTS 3 3|XIRR TRI.PAIEMENTS 2 3|MIRR 3 3|SLN AMORLIN 3 3|SYD 4 4|DB 4 5|DDB 4 5|EFFECT TAUX.EFFECTIF 2 2
NOMINAL TAUX.NOMINAL 2 2|CUMIPMT CUMUL.INTER 6 6|CUMPRINC CUMUL.PRINCPER 6 6|+RRI TAUX.INT.EQUIV 3 3|+PDURATION PDUREE 3 3
DSUM BDSOMME 3 3|DCOUNT BDNB 3 3|DCOUNTA BDNBVAL 3 3|DAVERAGE BDMOYENNE 3 3|DMAX BDMAX 3 3|DMIN BDMIN 3 3|DGET BDLIRE 3 3
CONVERT 3 3|BIN2DEC BINDEC 1 1|DEC2BIN DECBIN 1 2|HEX2DEC HEXDEC 1 1|DEC2HEX DECHEX 1 2|DELTA 1 2";

struct Function {
    name: &'static str,
    /// Empty when it is the same.
    french: &'static str,
    mark: &'static str,
    least: usize,
    most: usize,
}

/// A function by its name, in English or in French.
fn function(name: &str) -> Option<&'static Function> {
    static BY_NAME: LazyLock<HashMap<&str, Function>> = LazyLock::new(|| {
        let all = || FUNCTIONS.split(['|', '\n']).map(|f| f.split(' ').collect::<Vec<_>>()).filter(|f| f.len() > 2);
        let function = |f: &[&'static str]| Function {
            name: f[0].trim_start_matches(['+', '*']),
            french: if f.len() == 4 { f[1] } else { "" },
            mark: if f[0].starts_with('*') { "_xlfn._xlws." } else { ["", "_xlfn."][usize::from(f[0].starts_with('+'))] },
            least: f[f.len() - 2].parse().unwrap_or(0),
            most: f[f.len() - 1].parse().unwrap_or(255),
        };
        let mut by_name: HashMap<&str, Function> = all().filter(|f| f.len() == 4).map(|f| (f[1], function(&f))).collect();
        // VAR.P is a function in both, not the same one.
        by_name.extend(all().map(|f| (f[0].trim_start_matches(['+', '*']), function(&f))));
        by_name
    });
    BY_NAME.get(name.to_uppercase().as_str())
}

/// `formula` as the file wants it: commas between the arguments, and a mark before what came after Excel 2007. `None`
/// for what is no formula: Excel would call the whole file damaged.
fn written(formula: &str) -> Option<String> {
    let formula = formula.trim();
    if formula.is_empty() || formula.starts_with(['=', '>', '<', '*', '/', '^', '&', ',', ';', ')', '%']) {
        return None;
    }
    let (mut out, mut name, mut open, mut quote) = (String::new(), String::new(), vec![], None);
    for c in formula.chars() {
        if let Some(q) = quote {
            out.push(c);
            quote = quote.filter(|_| c != q);
            continue;
        }
        if c.is_alphanumeric() || matches!(c, '_' | '.') {
            name.push(c);
            continue;
        }
        if let Some(f) = function(&name).filter(|f| c == '(' && f.name.eq_ignore_ascii_case(&name)) {
            out.push_str(f.mark);
        }
        out.push_str(&std::mem::take(&mut name));
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '{' => open.push(c),
            ')' if open.pop() != Some('(') => return None,
            '}' if open.pop() != Some('{') => return None,
            _ => {}
        }
        out.push(if c == ';' && !open.contains(&'{') { ',' } else { c });
    }
    out.push_str(&name);
    (quote.is_none() && open.is_empty()).then_some(out)
}

/// The functions that fill several cells.
const SPILLS: [&str; 11] = ["FILTER", "SORT", "SORTBY", "UNIQUE", "SEQUENCE", "VSTACK", "HSTACK", "TEXTSPLIT", "RANDARRAY", "TAKE", "DROP"];

/// The book made of `text` (a CSV, or sheets as `sheets` reads them); what could not go in is said in `left`.
pub fn make(look: &Look, text: &str, is_csv: bool, name: &str, left: &mut Vec<String>) -> Result<Vec<u8>, String> {
    let sources = if is_csv { vec![(name.to_owned(), csv(text))] } else { sheets(text, left) };
    if sources.iter().all(|(_, rows)| rows.is_empty()) {
        return Err("no table: write each sheet as a `## Name` line, then a table or a ```csv block".into());
    }
    // The looks used: one for each format, bold or not, in the first row or not.
    let mut formats: Vec<(String, bool, bool)> = vec![(String::new(), false, false)];
    let mut book = Book::default();
    let mut marks: Vec<Vec<Vec<u32>>> = vec![];
    for (name, rows) in &sources {
        let mut sheet = Sheet { name: sheet_name(name, &book.sheets), ..Default::default() };
        if !is_csv && !name.is_empty() && *name != sheet.name {
            left.push(format!("the sheet {name} is named {}: formulas must use that name", sheet.name));
        }
        if rows.len() > ROWS {
            left.push(format!("{}: the rows after {ROWS} are left out", sheet.name));
        }
        // As many decimals as the most precise number of the column.
        let decimals = |c: usize| {
            let of = |r: &Vec<String>| {
                r.get(c)
                    .filter(|t| matches!(typed(t), (Value::Number(_), f) if f.is_empty()))
                    .and_then(|t| Some(t.trim().split_once('.')?.1.len()))
            };
            rows.iter().skip(1).filter_map(of).max().unwrap_or(0).min(10)
        };
        let width = rows.iter().map(Vec::len).max().unwrap_or(0).min(COLUMNS);
        let decimals: Vec<usize> = (0..width).map(decimals).collect();
        let mut sheet_marks = vec![];
        for (r, row) in rows.iter().take(ROWS).enumerate() {
            let mut cells = vec![];
            let mut row_marks = vec![];
            for (c, text) in row.iter().take(COLUMNS).enumerate() {
                let bare = text.trim().strip_prefix("**").and_then(|t| t.strip_suffix("**"));
                let text = bare.unwrap_or(text.trim());
                let mut say = |what: &str| left.push(format!("{}!{}{}: {what}", sheet.name, column(c), r + 1));
                let (value, format, formula) = match text.strip_prefix('=').filter(|f| !f.is_empty()) {
                    Some(formula) if written(formula).is_some() && edit::is_sound(formula) => {
                        (Value::Empty, written_format(rows, formula, 0), Some(formula.trim().into()))
                    }
                    Some(_) => {
                        say("not a formula, written as words");
                        (Value::Text(text.to_owned()), String::new(), None)
                    }
                    None => {
                        let (value, format) = typed(text);
                        (value, format, None)
                    }
                };
                let value = match value {
                    Value::Text(t) if t.len() > CELL && t.encode_utf16().count() > CELL => {
                        say("cut, a cell holds 32,767 letters");
                        let mut size = 0;
                        Value::Text(
                            t.chars()
                                .take_while(|c| {
                                    size += c.len_utf16();
                                    size <= CELL
                                })
                                .collect(),
                        )
                    }
                    Value::Text(t) if r > 0 && is_almost_number(&t) => {
                        say(&format!("{t} is kept as words, write 1234.5 for a number"));
                        Value::Text(t)
                    }
                    value => value,
                };
                let format = match (&value, &formula) {
                    (Value::Number(_), _) | (_, Some(_)) if r > 0 && format.is_empty() && decimals[c] > 0 => {
                        format!("0.{}", "0".repeat(decimals[c]))
                    }
                    _ => format,
                };
                let key = (format, bare.is_some(), r == 0);
                let mark = formats.iter().position(|f| *f == key).unwrap_or_else(|| {
                    formats.push(key);
                    formats.len() - 1
                });
                row_marks.push(mark as u32 + 1);
                cells.push(Cell { value, formula, look: mark as u32, ..Default::default() });
            }
            sheet.rows.push(cells);
            sheet_marks.push(row_marks);
        }
        marks.push(sheet_marks);
        book.sheets.push(sheet);
    }
    book.looks = formats
        .iter()
        .map(|(f, ..)| CellLook { format: if f.is_empty() { "General".into() } else { f.clone() }, ..Default::default() })
        .collect();
    for sheet in &mut book.sheets {
        for cell in sheet.rows.iter_mut().flatten() {
            cell.text = shown(&cell.value, &book.looks[cell.look as usize].format, false);
        }
    }
    calculate(&mut book, false, &mut { CELLS });

    let mut files = vec![];
    let (mut types, mut rels, mut list) = (String::new(), String::new(), String::new());
    for (i, (sheet, marks)) in book.sheets.iter().zip(&marks).enumerate() {
        let n = i + 1;
        types.push_str(&format!(r#"<Override PartName="/xl/worksheets/sheet{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#));
        rels.push_str(&format!(r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{n}.xml"/>"#));
        list.push_str(&format!(r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#, escape(&sheet.name)));
        files.push((format!("xl/worksheets/sheet{n}.xml"), sheet_xml(sheet, marks).into_bytes()));
        for (r, row) in sheet.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let Some(formula) = &cell.formula else { continue };
                let has = |names: &[&str]| {
                    tokens(formula)
                        .unwrap_or_default()
                        .iter()
                        .any(|t| matches!(t, Token::Name(n) if names.contains(&n.to_uppercase().as_str())))
                };
                let why = if has(&["LET", "LAMBDA"]) {
                    "LET and LAMBDA cannot be written by Pier, use cells instead"
                } else if has(&SPILLS) {
                    "this formula gives its first value only"
                } else if cell.value == Value::Empty {
                    "Pier cannot work out this formula, Excel will"
                } else {
                    continue;
                };
                left.push(format!("{}!{}{}: {why}", sheet.name, column(c), r + 1));
            }
        }
    }
    let n = book.sheets.len() + 1;
    let mut out = vec![
        ("[Content_Types].xml".to_owned(), format!(r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>{types}</Types>"#).into_bytes()),
        ("_rels/.rels".into(), format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#).into_bytes()),
        ("docProps/core.xml".into(), core(&look.title).into_bytes()),
        // Excel works every formula out again as it opens the file.
        ("xl/workbook.xml".into(), format!(r#"{XML}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{list}</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>"#).into_bytes()),
        ("xl/_rels/workbook.xml.rels".into(), format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#).into_bytes()),
        ("xl/styles.xml".into(), styles(look, &formats).into_bytes()),
    ];
    out.extend(files);
    Ok(pack(&out))
}

/// A name Excel takes, that no sheet before has.
fn sheet_name(name: &str, before: &[Sheet]) -> String {
    let fits = |name: &str, most: usize| -> String {
        let mut size = 0;
        name.chars()
            .take_while(|c| {
                size += c.len_utf16();
                size <= most
            })
            .collect()
    };
    let clean: String = name.chars().filter(|c| !"[]:*?/\\".contains(*c) && !c.is_control()).collect();
    let clean = fits(clean.trim_matches([' ', '\'']), 31);
    let clean = clean.trim_matches([' ', '\'']);
    let base = if clean.is_empty() { format!("Sheet{}", before.len() + 1) } else { clean.to_owned() };
    let taken = |n: &str| before.iter().any(|s| s.name.to_lowercase() == n.to_lowercase());
    (1..).map(|i| if i == 1 { base.clone() } else { format!("{} {i}", fits(&base, 25)) }).find(|n| !taken(n)).unwrap_or(base)
}

/// The format of a formula among `rows` as they are written.
fn written_format(rows: &[Vec<String>], formula: &str, depth: u32) -> String {
    if depth > 4 {
        return String::new();
    }
    formula_format(formula, |(r, c)| {
        let text = rows.get(r)?.get(c)?.trim_matches('*');
        Some(text.strip_prefix('=').map_or_else(|| typed(text).1, |formula| written_format(rows, formula, depth + 1)))
    })
}

/// The format of what a formula gives, by those of the cells it reads: money if one is money, else what they all are.
fn formula_format(formula: &str, of: impl Fn(Place) -> Option<String>) -> String {
    let upper = formula.to_uppercase();
    // Another sheet's cells are not at hand: no format is better than one of the wrong cell.
    const COUNTS: [&str; 10] = ["COUNT", "RANK", "MATCH", "XMATCH", "YEAR(", "MONTH(", "DAY", "ROW", "LEN(", "WEEKDAY("];
    if COUNTS.iter().any(|f| upper.trim_start().starts_with(f)) || upper.contains('!') {
        return String::new();
    }
    let mut all = tokens(formula).unwrap_or_default();
    // What `IF` tests says nothing of what it gives.
    if upper.trim_start().starts_with("IF(") {
        let mut open = 0;
        let test = all.iter().position(|t| {
            open += i32::from(*t == Token::Sign("(")) - i32::from(*t == Token::Sign(")"));
            open == 1 && *t == Token::Sign(",")
        });
        all.drain(..test.map_or(0, |i| i + 1));
    }
    let names = all.iter().filter_map(|t| if let Token::Name(n) = t { place(n) } else { None });
    let formats: Vec<String> = names.filter_map(of).collect();
    // A date and some days, or the first or last of several dates.
    let dates = formats.iter().filter(|f| f.starts_with('y')).count();
    let plain = all.iter().all(|t| matches!(t, Token::Name(_) | Token::Number(_) | Token::Sign("+" | "-")));
    let one_of = (upper.trim_start().starts_with("MIN(") || upper.trim_start().starts_with("MAX(")) && upper.matches('(').count() == 1;
    if dates == 1 && plain && formats.iter().all(|f| f.is_empty() || f.starts_with('y')) || dates > 0 && one_of && dates == formats.len() {
        return "yyyy-mm-dd".into();
    }
    let money = formats.iter().find(|f| f.contains(['€', '$', '£']));
    // Money over money is a part of it.
    let by_a_number = || all.windows(2).any(|t| t[0] == Token::Sign("/") && matches!(t[1], Token::Number(_)));
    if money.is_some()
        && all.contains(&Token::Sign("/"))
        && !upper.contains("COUNT")
        && !by_a_number()
        && formats.iter().all(|f| f.contains(['€', '$', '£']))
    {
        // A part of another amount is an amount; a part times 100 is neither.
        if !all.contains(&Token::Sign("*")) {
            return "0%".into();
        }
        if all.iter().any(|t| matches!(t, Token::Number(_))) {
            return String::new();
        }
    }
    match (money, formats.first()) {
        // The cents of a sum show even when its first line has none.
        (Some(money), _) => {
            if money.contains("0.0") {
                money.clone()
            } else {
                money.replace("#,##0", "#,##0.00")
            }
        }
        (_, Some(first)) if formats.iter().all(|f| f == first) && !first.starts_with('y') => first.clone(),
        _ => String::new(),
    }
}

fn sheet_xml(sheet: &Sheet, marks: &[Vec<u32>]) -> String {
    let columns = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = format!(
        r#"{XML}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><cols>"#
    );
    for c in 0..columns {
        let wide = sheet.rows.iter().filter_map(|r| r.get(c)).map(|c| c.text.chars().count()).max().unwrap_or(0).clamp(7, 48);
        out.push_str(&format!(r#"<col min="{0}" max="{0}" width="{1}" customWidth="1"/>"#, c + 1, wide as f32 * 1.1 + 2.0));
    }
    out.push_str("</cols><sheetData>");
    for (r, (row, marks)) in sheet.rows.iter().zip(marks).enumerate() {
        out.push_str(&format!(r#"<row r="{}">"#, r + 1));
        for (c, (cell, mark)) in row.iter().zip(marks).enumerate() {
            let at = format!(r#"r="{}{}" s="{mark}""#, column(c), r + 1);
            let formula = cell.formula.as_deref().and_then(written).map(|f| format!("<f>{}</f>", escape(&f))).unwrap_or_default();
            out.push_str(&match &cell.value {
                Value::Empty if formula.is_empty() => continue,
                Value::Empty => format!("<c {at}>{formula}</c>"),
                Value::Number(n) => format!("<c {at}>{formula}<v>{n}</v></c>"),
                Value::Yes(b) => format!(r#"<c {at} t="b">{formula}<v>{}</v></c>"#, u8::from(*b)),
                Value::Error(e) => format!(r#"<c {at} t="e">{formula}<v>{}</v></c>"#, escape(e)),
                Value::Text(t) if formula.is_empty() => {
                    format!(r#"<c {at} t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, escape(t))
                }
                Value::Text(t) => format!(r#"<c {at} t="str">{formula}<v>{}</v></c>"#, escape(t)),
            });
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData></worksheet>");
    out
}

fn styles(look: &Look, formats: &[(String, bool, bool)]) -> String {
    let font = escape(look.font());
    let (mut list, mut xfs) = (String::new(), String::new());
    for (i, (format, bold, head)) in formats.iter().enumerate() {
        let id = if format.is_empty() { 0 } else { 164 + i };
        if id > 0 {
            list.push_str(&format!(r#"<numFmt numFmtId="{id}" formatCode="{}"/>"#, escape(format)));
        }
        if *head {
            xfs.push_str(&format!(r#"<xf numFmtId="{id}" fontId="1" fillId="2" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment vertical="center" wrapText="1"/></xf>"#));
            continue;
        }
        xfs.push_str(&format!(
            r#"<xf numFmtId="{id}" fontId="{}" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf>"#,
            u8::from(*bold)
        ));
    }
    let list = if list.is_empty() { list } else { format!(r#"<numFmts count="{}">{list}</numFmts>"#, list.matches("<numFmt ").count()) };
    let n = formats.len() + 1;
    format!(
        r#"{XML}<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{list}<fonts count="2"><font><sz val="11"/><name val="{font}"/></font><font><b/><sz val="11"/><name val="{font}"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FF{}"/><bgColor indexed="64"/></patternFill></fill></fills><borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border><border><left/><right/><top/><bottom style="thin"><color rgb="FF{}"/></bottom><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="{n}"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>{xfs}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
        tint(look.accent(), 0.86),
        look.accent()
    )
}

/// The book for Pi: each sheet as CSV lines, then its formulas.
pub fn text(book: &Book) -> String {
    let mut out = String::new();
    for sheet in &book.sheets {
        let columns = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
        out.push_str(&format!("## {} ({} rows, columns A-{})\n", sheet.name, sheet.rows.len(), column(columns.max(1) - 1)));
        let mut formulas = vec![];
        for (r, row) in sheet.rows.iter().enumerate() {
            let cells: Vec<String> = row
                .iter()
                .map(|c| {
                    if c.text.contains([',', '"', '\n']) {
                        format!("\"{}\"", c.text.replace('"', "\"\"").replace('\n', " "))
                    } else {
                        c.text.clone()
                    }
                })
                .collect();
            out.push_str(cells.join(",").trim_end_matches(','));
            out.push('\n');
            formulas.extend(
                row.iter().enumerate().filter_map(|(c, cell)| cell.formula.as_deref().map(|f| format!("{}{} ={f}", column(c), r + 1))),
            );
        }
        if !formulas.is_empty() {
            let more = formulas.len().saturating_sub(30);
            formulas.truncate(30);
            out.push_str(&format!(
                "Formulas: {}{}\n",
                formulas.join("; "),
                if more > 0 { format!("; {more} more") } else { String::new() }
            ));
        }
        out.push('\n');
    }
    if book.cut {
        out.push_str("(Too big: the rows after these are left out.)\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(sheet: &Sheet) -> Vec<Vec<&str>> {
        sheet.rows.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect()).collect()
    }

    #[test]
    fn a_book_made_is_read_back_with_its_sums() {
        let text = "## Sales\n\n|Item|Price|Sold|Total|Day|\n|-|-|-|-|-|\n|Tea|2.50 €|10|=B2*C2|2026-01-31|\n|Milk|1.20 €|100|=B3*C3|2024-02-29|\n|**All**||=SUM(C2:C3)|=SUM(D2:D3)||\n\n## Share\n\n```csv\nName,Part,Code\n\"Tea, green\",12%,007\nRest,=1-B2,=IF(Sales!C4>100,\"many\",\"few\")\nMean,=AVERAGE(B2:B3),=XLOOKUP(1,2,3)\n```\n";
        let mut left = vec![];
        let bytes = make(&Look::default(), text, false, "x", &mut left).unwrap();
        assert_eq!(left, ["Share!C4: Pier cannot work out this formula, Excel will"]);
        let zip = Zip::new(bytes).unwrap();
        for name in ["[Content_Types].xml", "xl/workbook.xml", "xl/styles.xml", "xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml"] {
            roxmltree::Document::parse(&zip.text(name).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let book = read(&zip).unwrap();
        assert_eq!(
            rows(&book.sheets[0])[1..],
            [
                vec!["Tea", "2.50 €", "10", "25.00 €", "2026-01-31"],
                vec!["Milk", "1.20 €", "100", "120.00 €", "2024-02-29"],
                vec!["All", "", "110", "145.00 €"],
            ]
        );
        assert_eq!(
            rows(&book.sheets[1])[1..],
            [vec!["Tea, green", "12%", "007"], vec!["Rest", "88%", "many"], vec!["Mean", "50%", "=XLOOKUP(1,2,3)"]]
        );
        let look = |r: usize, c: usize| &book.looks[book.sheets[0].rows[r][c].look as usize];
        assert!(look(0, 0).bold && look(0, 0).fill.is_some() && look(3, 0).bold && !look(1, 0).bold);
        let said = super::text(&book);
        assert!(said.contains("\"Tea, green\",12%,007") && said.contains("D2 =B2*C2"), "{said}");
    }

    fn made(text: &str, is_csv: bool) -> (Book, Vec<String>, String) {
        let mut left = vec![];
        let zip = Zip::new(make(&Look::default(), text, is_csv, "x", &mut left).unwrap()).unwrap();
        (read(&zip).unwrap(), left, zip.text("xl/worksheets/sheet1.xml").unwrap())
    }

    #[test]
    fn what_is_written_is_what_shows() {
        // Each with its number, and as it shows.
        for (text, number, shows) in [
            ("2,40 €", 2.4, "2.40 €"),
            ("1.234,50 €", 1234.5, "1,234.50 €"),
            ("$1,234", 1234.0, "$1,234"),
            ("$1.234", 1.234, "$1.234"),
            ("0,125 €", 0.125, "0.125 €"),
            ("1.234.567,5 €", 1_234_567.5, "1,234,567.50 €"),
            ("1.234,567 €", 1234.567, "1,234.567 €"),
            ("1,234", 1234.0, "1,234"),
            ("-1,234,567.25", -1_234_567.25, "-1,234,567.25"),
            ("0.125%", 0.00125, "0.125%"),
            ("123456789012", 123_456_789_012.0, "123456789012"),
        ] {
            let (value, format) = typed(text);
            assert_eq!(value, Value::Number(number), "{text}");
            assert_eq!(shown(&value, &format, false), shows, "{text}");
        }
        for text in ["1.500 €", "2,50", "1,23", "007", "1234567890123456", "12,34,567", "2026-02-30"] {
            assert_eq!(typed(text).0, Value::Text(text.into()));
        }
        for text in ["2,50", "1 234", "1\u{202F}234,5", "-2,50", "12,5 %", "($50)", "(1,234.50)", "1.234.567 €", "1.500 €", ".5", "+5"]
        {
            assert!(is_almost_number(text), "{text}");
        }
        for text in ["007", "06 12 34 56 78", "2026-02-30", "10-20", "1.2.3", "12345678901234567", "Tea 5", "-", "", "3, 4", "12:30"] {
            assert!(!is_almost_number(text), "{text}");
        }
        let (book, left, _) = made("|2024|12%|x|\n|-|-|-|\n||7|2,50|\n", false);
        assert_eq!(rows(&book.sheets[0]), [vec!["2024", "12%", "x"], vec!["", "7", "2,50"]]);
        assert_eq!(left, ["Sheet1!C2: 2,50 is kept as words, write 1234.5 for a number"]);
    }

    #[test]
    fn formulas_are_written_as_excel_wants_them() {
        let text = "a;b\n1;\"=IF(A2>0;\"\"x;y\"\";\"\"n\"\")\"\n2;\"=XLOOKUP(1;A2:A3;A2:A3)\"\n3;=)(\n4;=> next\n5;\"=SUM(FILTER(A2:A3;A2:A3>1))\"\n";
        let (book, left, xml) = made(text, true);
        for part in
            ["<f>IF(A2&gt;0,&quot;x;y&quot;,&quot;n&quot;)</f>", "<f>_xlfn.XLOOKUP(1,A2:A3,A2:A3)</f>", "<f>SUM(_xlfn._xlws.FILTER("]
        {
            assert!(xml.contains(part) || xml.contains(&part.replace("&quot;", "\"")), "{part} in {xml}");
        }
        assert_eq!(book.sheets[0].rows[1][1].text, "x;y");
        assert_eq!(book.sheets[0].rows[2][1].formula.as_deref(), Some("XLOOKUP(1,A2:A3,A2:A3)"));
        assert_eq!(book.sheets[0].rows[3][1].text, "=)(");
        assert!(
            left.iter().any(|l| l == "x!B4: not a formula, written as words") && left.iter().any(|l| l.starts_with("x!B5: not a formula")),
            "{left:?}"
        );
        assert!(written("SUM({1;2},A1)").is_some_and(|f| f == "SUM({1;2},A1)") && written("'It;s'!A1").is_some_and(|f| f.contains(';')));
        assert!(written("SUM(A1").is_none() && written("\"a").is_none());
        // Only the branch taken counts, and the errors of the test.
        let (book, ..) =
            made("a,b\n0,\"=IF(A2=0,0,1/A2)\"\n1,\"=IF(1/0,1,2)\"\n2,=9^999\n3,=COUNTIF(A2)\n4,\"=COUNTIF(A2:A5,\"\">1\"\")\"\n", true);
        let texts: Vec<&str> = book.sheets[0].rows[1..].iter().map(|r| r[1].text.as_str()).collect();
        assert_eq!(texts, ["0", "#DIV/0!", "#NUM!", "=COUNTIF(A2)", "2"]);
    }

    #[test]
    fn formulas_give_what_excel_gives() {
        let text = |formula: &str| {
            let rows = "Item;Sold;Part;Day\nTea green;10;40%;2025-06-01\nTea black;20;60%;2026-01-31\nMilk;5;75%;2026-03-01\n;0.1;0.2;0.3\n=1/3;=1/3;=1/0;\n";
            let (book, ..) = made(&format!("{rows}\"{}\"\n", formula.replace('"', "\"\"")), true);
            book.sheets[0].rows[6][0].text.clone()
        };
        for (formula, gives) in [
            ("=-2^2", "4"),
            ("=2^3^2", "64"),
            ("=1-2^2", "-3"),
            ("=2^-1", "0.5"),
            ("=-50%", "-0.5"),
            ("=COUNTIF(A2:A4,\"Tea*\")", "2"),
            ("=COUNTIF(A2:A4,\"?ilk\")", "1"),
            ("=COUNTIF(A2:A4,\"<>tea*\")", "1"),
            ("=SUMIF(A2:A4,\"*black*\",B2:B4)", "20"),
            ("=COUNTIF(C2:C4,\">50%\")", "2"),
            ("=COUNTIF(D2:D4,\">=2026-01-01\")", "2"),
            ("=COUNTIF(D2:D4,\"2026-01-31\")", "1"),
            ("=COUNTIF(A6:C6,A6)", "2"),
            ("=IF(C6>10,\"high\",\"low\")", "#DIV/0!"),
            ("=\"T: \"&C6", "#DIV/0!"),
            ("=IF(SUM(B5:C5)=D5,\"OK\",\"MISMATCH\")", "OK"),
            ("=IF(\"5\"=5,1,0)", "0"),
            // The empty cells after the last row count too, and a number has 15 digits among words.
            ("=COUNTIF(A8:A24,\"\")", "17"),
            ("=COUNTIF(B8:C20,\"<>20\")", "26"),
            ("=\"T \"&1/3", "T 0.333333333333333"),
            ("=\"T \"&1234567890.55", "T 1234567890.55"),
        ] {
            assert_eq!(text(formula), gives, "{formula}");
        }
        assert!(written("IFNA(STDEV.S(A1),1)").is_some_and(|f| f == "_xlfn.IFNA(_xlfn.STDEV.S(A1),1)"));
    }

    #[test]
    fn rows_and_columns_not_shown_are_known() {
        let zip = Zip::new(make(&Look::default(), "a,b\n1,2\n3,4\n5,6\n7,8", true, "x", &mut vec![]).unwrap()).unwrap();
        let name = "xl/worksheets/sheet1.xml";
        let text = zip.text(name).unwrap().replace(r#"<col min="2" "#, r#"<col min="2" hidden="true" "#);
        let text = text.replace(r#"<row r="2">"#, r#"<row r="2" hidden="1">"#).replace(r#"<row r="4">"#, r#"<row r="4" hidden="true">"#);
        let book = read(&Zip::new(zip.with(&[(name, Some(text.into()))])).unwrap()).unwrap();
        let sheet = &book.sheets[0];
        assert_eq!(sheet.widths[&1], 0.0);
        assert_eq!((0..6).map(|line| sheet.row(line)).collect::<Vec<_>>(), [0, 2, 4, 5, 6, 7]);
        assert_eq!((0..6).map(|r| sheet.line(r)).collect::<Vec<_>>(), [0, 1, 1, 2, 2, 3]);
        assert!(sheet.is_hidden(1) && !sheet.is_hidden(2) && sheet.is_hidden(3));
    }

    #[test]
    fn a_formula_takes_the_format_of_what_it_reads() {
        let rows = csv("Item,Price,Sold,Part,Day\nTea,$2,10,12%,2026-01-31\nMilk,$1.50,3,30%,2026-03-01\n");
        for (formula, format) in [
            ("B2*C2", "\"$\"#,##0.00"),
            ("SUM(B2:B3)", "\"$\"#,##0.00"),
            ("B2/SUM(B2:B3)", "0%"),
            ("(B2+B3)/2", "\"$\"#,##0.00"),
            ("COUNT(B2:B3)", ""),
            ("Other!B2", ""),
            ("B2/B3*B3", "\"$\"#,##0.00"),
            ("B2/B3*100", ""),
            ("IF(B2>1,1,0)", ""),
            ("IF(C2>1,B2,0)", "\"$\"#,##0.00"),
            ("RANK(B2,B2:B3)", ""),
            ("E2+30", "yyyy-mm-dd"),
            ("MAX(E2:E3)", "yyyy-mm-dd"),
            ("E3-E2", ""),
            ("SUM(D2:D3)", "0%"),
        ] {
            assert_eq!(written_format(&rows, formula, 0), format, "{formula}");
        }
    }

    #[test]
    fn a_long_running_total_and_a_crafted_formula_are_no_harm() {
        let mut text = String::from("In,Total\n");
        (2..=3000).for_each(|r| text.push_str(&format!("1,=B{}+A{r}\n", r - 1)));
        // From the last one down to the first, as on a sheet read before the one it sums up.
        let last = crate::document::roomy(|| {
            let text = format!("## Sum\n```csv\nAll\n=Rows!B3000\n```\n## Rows\n```csv\n{}```\n", text.replacen("=B1+A2", "=A2", 1));
            Ok(made(&text, false).0.sheets[0].rows[1][0].text.clone())
        });
        assert_eq!(last.unwrap(), "2999");
        let deep = format!("a\n={}1{}\n", "(".repeat(20_000), ")".repeat(20_000));
        assert!(crate::document::roomy(|| Ok(made(&deep, true).0.sheets[0].rows[1][0].text.starts_with("=((("))).unwrap());
    }

    #[test]
    fn numbers_show_as_excel_shows_them() {
        for (n, format, expected) in [
            (1234.5, "General", "1234.5"),
            (0.1 + 0.2, "General", "0.3"),
            (1_234_567.891, "#,##0.00", "1,234,567.89"),
            (-3.0, "0;(0)", "(3)"),
            (0.256, "0.0%", "25.6%"),
            (1500.0, "\"$\"#,##0", "$1,500"),
            (12.0, "[$€-40C] #,##0.00", "€ 12.00"),
            (46_053.5, "dd/mm/yyyy hh:mm", "31/01/2026 12:00"),
            (46_053.0, "mmmm yyyy", "January 2026"),
            (46_053.0, "ddd d mmm", "Sat 31 Jan"),
            (0.75, "h:mm AM/PM", "6:00 PM"),
            (0.0, "0.00;-0.00;\"-\"", "-"),
            (2_500_000.0, "0.0,,\"M\"", "2.5M"),
            (5.0, "0 \"days\"", "5 days"),
            (1.5, "[h]:mm:ss", "36:00:00"),
            (0.0625, "[mm]:ss", "90:00"),
            (0.5, "h\"h\"mm", "12h00"),
            (46_053.0, "d\\/m\\/yyyy", "31/1/2026"),
            (1.005, "0.00", "1.01"),
            (-12.5, "General;[Red]\\-General", "-12.5"),
            (1234.5, "General\" kg\"", "1234.5 kg"),
            (0.0, "_-* #,##0.00\\ \"€\"_-;\\-* #,##0.00\\ \"€\"_-;_-* \"-\"??\\ \"€\"_-;_-@_-", "- €"),
            (2.5, "0", "3"),
            (1500.0, "[>=1000]0.0,\"k\";0", "1.5k"),
            (15.0, "[>=1000]0.0,\"k\";0", "15"),
        ] {
            assert_eq!(number(n, format, false), expected, "{n} as {format}");
        }
        assert_eq!(
            (column(0), column(25), column(26), column(701), column(702)),
            ("A".into(), "Z".into(), "AA".into(), "ZZ".into(), "AAA".into())
        );
        assert_eq!(place("$AB$12"), Some((11, 27)));
        // A formula that leads to itself, and one deeper than can be followed.
        let bytes = make(&Look::default(), "a,b\n=B2,=A2\n1,=1/0", true, "x", &mut vec![]).unwrap();
        assert_eq!(rows(&read(&Zip::new(bytes).unwrap()).unwrap().sheets[0])[1..], [vec!["=B2", "=A2"], vec!["1", "#DIV/0!"]]);
    }
}
