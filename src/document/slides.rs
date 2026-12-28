//! PowerPoint files: read as slides to draw, their words changed in place, made from Markdown.

use super::source::{self, Block, Look, Run, Words, escape};
use super::word::{XML, core, numbers, shares, tint};
use super::zip::{Zip, pack};
use super::{Rgb, is_dark, rgb, theme, toned, xml as parse};
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// Sizes and places are in points.
#[derive(Default)]
pub struct Deck {
    pub width: f32,
    pub height: f32,
    pub slides: Vec<Slide>,
    /// The pictures used, by their name in the file.
    pub pictures: HashMap<String, Arc<[u8]>>,
}

#[derive(Default)]
pub struct Slide {
    pub background: Option<Rgb>,
    /// From the back to the front.
    pub items: Vec<Item>,
    /// The speaker's notes.
    pub notes: String,
    /// Its name in the file.
    part: String,
}

pub struct Item {
    /// Left, top, width, height.
    pub place: [f32; 4],
    /// Its colour, and how much it hides what is behind (1: all of it).
    pub fill: Option<(Rgb, f32)>,
    pub line: Option<(Rgb, f32)>,
    pub shape: Shape,
    pub what: What,
    /// A slide's title.
    title: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Square,
    Round,
    Ellipse,
    /// From a corner to the other; true: from the bottom left.
    Line(bool),
}

pub enum What {
    Nothing,
    Text(Text),
    /// Its name in `Deck::pictures`, and the part of it that shows (left, top, right, bottom, from 0 to 1).
    Picture(String, [f32; 4]),
    Table {
        widths: Vec<f32>,
        /// The height of each row, and its cells.
        rows: Vec<(f32, Vec<TableCell>)>,
    },
    /// Something Pier does not draw: its name.
    Other(&'static str),
}

pub struct TableCell {
    pub text: Text,
    pub fill: Option<Rgb>,
    /// How many columns and rows it takes.
    pub span: [usize; 2],
    /// Under one that takes several.
    pub under: bool,
}

#[derive(Default, Clone)]
pub struct Text {
    pub lines: Vec<Line>,
    /// Where it is held: 0 at the top, 0.5 in the middle, 1 at the bottom.
    pub anchor: f32,
    /// Left, top, right, bottom.
    pub margin: [f32; 4],
    pub wrap: bool,
    /// Quarter turns, clockwise.
    pub turn: i8,
    /// Only the number of its slide.
    pub number: bool,
    /// What it says while a placeholder is empty.
    pub hint: &'static str,
    /// Its paragraphs in the slide's XML, as read; none for what cannot be changed here (the layout's).
    paragraphs: Vec<Range<usize>>,
    /// The look of what was last taken out, and where: what is typed in its place has it.
    lost: Option<(usize, Letters)>,
}

#[derive(Clone)]
pub struct Line {
    /// 0 at the left, 0.5 in the middle, 1 at the right.
    pub align: f32,
    pub level: usize,
    /// The point or the number before it.
    pub sign: String,
    pub indent: f32,
    pub before: f32,
    pub letters: Vec<Letters>,
    /// The size of its letters, for an empty one too.
    pub size: f32,
    /// The look of what is typed in it while it is empty.
    pub blank: Letters,
    bullet: Bullet,
    /// The room it asks for above and under it.
    space: [f32; 2],
    /// Where it is in the slide's XML (both halves of one cut in two are at the same place), and in there its properties
    /// and those of its end.
    place: Range<usize>,
    props: Range<usize>,
    end: Range<usize>,
    /// Not as in the file any more.
    changed: bool,
}

#[derive(Clone)]
enum Bullet {
    None,
    Sign(String),
    Number { from: usize, alpha: bool },
}

#[derive(Clone, Debug, Default)]
pub struct Letters {
    /// A line break is one of its own.
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Rgb,
    /// A field or an equation, or something Pier does not know: it stays as it is, or goes whole.
    whole: bool,
    /// Where it is in the slide's XML (nowhere once changed), its properties, and the link in these.
    place: Range<usize>,
    props: Range<usize>,
    link: Range<usize>,
    /// Typed beside a link, not in it.
    unlinked: bool,
    /// Bold, italic and underlined, where they were set here.
    set: [Option<bool>; 3],
}

fn is(node: &Node, name: &str) -> bool {
    node.tag_name().name() == name
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| is(n, name))
}

/// The one `path` leads to, a name a step.
fn down<'a, 'i>(node: Node<'a, 'i>, path: &[&str]) -> Option<Node<'a, 'i>> {
    path.iter().try_fold(node, |n, name| child(n, name))
}

/// A number of an attribute, `by` how many make one.
fn n(node: Node, name: &str, by: f32) -> Option<f32> {
    node.attribute(name)?.parse::<f32>().ok().map(|v| v / by)
}

const EMU: f32 = 12700.0;
/// Tables in tables, groups in groups: no deeper.
const DEEPEST: u32 = 20;

/// What a slide takes from below it, the nearest first: its layout, then its master.
struct Below<'a, 'i> {
    xml: Node<'a, 'i>,
    links: HashMap<String, (String, String)>,
}

struct Reader<'a, 'i> {
    colors: &'a HashMap<String, Rgb>,
    /// The theme's name of `tx1`, `bg1`… (`clrMap` of the master).
    names: HashMap<String, String>,
    below: Vec<Below<'a, 'i>>,
    /// What every text of the file starts from.
    default: Option<Node<'a, 'i>>,
}

/// How a shape's own places become the slide's (groups): a scale, then a shift.
#[derive(Clone, Copy)]
struct Turn {
    scale: [f32; 2],
    shift: [f32; 2],
}

pub fn read(zip: &Zip) -> Result<Deck, String> {
    let main = zip.links("").into_values().find(|(kind, _)| kind == "officeDocument").map_or("ppt/presentation.xml".into(), |(_, to)| to);
    let text = zip.text(&main).ok_or("This is not a PowerPoint file.")?;
    let xml = parse(&text)?;
    let root = xml.root_element();
    let size = child(root, "sldSz");
    let side = |name: &str, or: f32| size.and_then(|s| n(s, name, EMU)).filter(|v| *v >= 10.0).unwrap_or(or);
    let mut deck = Deck { width: side("cx", 960.0), height: side("cy", 540.0), ..Default::default() };
    let links = zip.links(&main);
    let ids = child(root, "sldIdLst").map(|l| l.children().filter(Node::is_element).collect::<Vec<_>>()).unwrap_or_default();
    let mut themes: HashMap<String, HashMap<String, Rgb>> = HashMap::new();
    for id in ids {
        // `r:id`, not its plain `id`.
        let id = id.attributes().find(|a| a.name() == "id" && a.namespace().is_some()).map(|a| a.value()).unwrap_or_default();
        let Some((_, name)) = links.get(id) else { continue };
        // Listed twice, which PowerPoint never does: an edit of one would be lost in the other.
        if deck.slides.iter().any(|s| s.part == *name) {
            continue;
        }
        let slide = slide(zip, name, child(root, "defaultTextStyle"), &mut themes, &mut deck.pictures);
        deck.slides.push(slide.ok_or("The file is damaged.")?);
    }
    if deck.slides.is_empty() {
        return Err("There is no slide in this file.".into());
    }
    Ok(deck)
}

fn slide(
    zip: &Zip,
    name: &str,
    default: Option<Node>,
    themes: &mut HashMap<String, HashMap<String, Rgb>>,
    pictures: &mut HashMap<String, Arc<[u8]>>,
) -> Option<Slide> {
    let to = |links: &HashMap<String, (String, String)>, kind: &str| links.values().find(|(k, _)| k == kind).map(|(_, to)| to.clone());
    let text = zip.text(name)?;
    let xml = parse(&text).ok()?;
    let links = zip.links(name);
    let layout = to(&links, "slideLayout").unwrap_or_default();
    let layout_links = zip.links(&layout);
    let master = to(&layout_links, "slideMaster").unwrap_or_default();
    let master_links = zip.links(&master);
    let (layout_text, master_text) = (zip.text(&layout).unwrap_or_default(), zip.text(&master).unwrap_or_default());
    let (layout_xml, master_xml) = (parse(&layout_text).ok(), parse(&master_text).ok());
    let theme_name = to(&master_links, "theme").unwrap_or_default();
    let colors = &*themes.entry(theme_name.clone()).or_insert_with(|| theme(&zip.text(&theme_name).unwrap_or_default()));
    // A dark slide in a light deck has its own.
    let own = |x: Option<&Document<'_>>| -> Option<HashMap<String, String>> {
        let map = down(x?.root_element(), &["clrMapOvr", "overrideClrMapping"])?;
        Some(map.attributes().map(|a| (a.name().to_owned(), a.value().to_owned())).collect())
    };
    let own = own(Some(&xml)).or_else(|| own(layout_xml.as_ref()));
    let names = master_xml.as_ref().and_then(|x| child(x.root_element(), "clrMap"));
    let names = names.map(|m| m.attributes().map(|a| (a.name().to_owned(), a.value().to_owned())).collect()).unwrap_or_default();
    let names = own.unwrap_or(names);
    let below: Vec<Below> = [(layout_xml.as_ref(), layout_links), (master_xml.as_ref(), master_links)]
        .into_iter()
        .filter_map(|(x, links)| Some(Below { xml: x?.root_element(), links }))
        .collect();
    let reader = Reader { colors, names, below, default };
    let root = xml.root_element();
    let mut out = Slide { part: name.to_owned(), ..Default::default() };
    let mut found = vec![];

    let backgrounds = std::iter::once((root, &links)).chain(reader.below.iter().map(|b| (b.xml, &b.links)));
    if let Some((bg, links)) = backgrounds.filter_map(|(x, l)| Some((down(x, &["cSld", "bg"])?, l))).next() {
        match child(bg, "bgPr") {
            Some(props) => {
                out.background = reader.fill(props);
                if let Some(blip) = down(props, &["blipFill", "blip"]) {
                    found.push((blip, links));
                }
            }
            None => out.background = child(bg, "bgRef").and_then(|n| reader.color(n)),
        }
    }
    let plain = Turn { scale: [1.0, 1.0], shift: [0.0, 0.0] };
    let whole = down(root, &["cSld", "spTree"])?;
    let mut items = vec![];
    // What the layout and the master draw themselves (a logo, a band), under the slide's own.
    let shows = |x: Node| x.attribute("showMasterSp") != Some("0");
    if shows(root) {
        let from_master = reader.below.first().is_none_or(|l| shows(l.xml));
        for (i, below) in reader.below.iter().enumerate().rev() {
            if (i == 0 || from_master)
                && let Some(tree) = down(below.xml, &["cSld", "spTree"])
            {
                reader.shapes(tree, &below.links, plain, false, &mut items, 0);
            }
        }
    }
    lock(&mut items);
    reader.shapes(whole, &links, plain, true, &mut items, 0);
    // A picture as the background: all of the slide, behind.
    for (blip, links) in found {
        if let Some(name) = target(blip, links) {
            let place = [0.0, 0.0, f32::INFINITY, f32::INFINITY];
            items.insert(
                0,
                Item { place, fill: None, line: None, shape: Shape::Square, what: What::Picture(name, [0.0, 0.0, 1.0, 1.0]), title: false },
            );
        }
    }
    for item in &items {
        if let What::Picture(name, _) = &item.what
            && !pictures.contains_key(name)
            && let Some(bytes) = zip.get(name)
        {
            pictures.insert(name.clone(), bytes.into());
        }
    }
    out.items = items;
    if let Some(text) = to(&links, "notesSlide").and_then(|n| zip.text(&n))
        && let Ok(xml) = parse(&text)
    {
        let body = |s: &Node| down(*s, &["nvSpPr", "nvPr", "ph"]).is_some_and(|p| p.attribute("type") == Some("body"));
        let lines = xml.descendants().filter(|n| is(n, "sp") && body(n)).flat_map(|s| s.descendants()).filter(|n| is(n, "p"));
        let lines: Vec<String> = lines.map(|p| p.descendants().filter(|n| is(n, "t")).filter_map(|t| t.text()).collect()).collect();
        out.notes = lines.join("\n").trim().to_owned();
    }
    Some(out)
}

/// Their words are not to be changed here.
fn lock(items: &mut [Item]) {
    for item in items {
        match &mut item.what {
            What::Text(text) => text.paragraphs.clear(),
            What::Table { rows, .. } => rows.iter_mut().flat_map(|(_, cells)| cells).for_each(|c| c.text.paragraphs.clear()),
            _ => {}
        }
    }
}

/// The picture that fills `node`, cut as it says.
fn picture(node: Node, links: &HashMap<String, (String, String)>) -> Option<What> {
    let fill = child(node, "blipFill")?;
    let cut = child(fill, "srcRect");
    let side = |name: &str| cut.and_then(|c| n(c, name, 100_000.0)).unwrap_or(0.0).clamp(0.0, 0.99);
    Some(What::Picture(target(child(fill, "blip")?, links)?, [side("l"), side("t"), 1.0 - side("r"), 1.0 - side("b")]))
}

/// The quarter turns of a shape, as near as they are.
fn quarters(x: Node) -> i8 {
    (n(x, "rot", 5_400_000.0).unwrap_or(0.0).round() as i64).rem_euclid(4) as i8
}

/// The name of the picture `blip` shows.
fn target(blip: Node, links: &HashMap<String, (String, String)>) -> Option<String> {
    let id = blip.attributes().find(|a| a.name() == "embed")?.value();
    links.get(id).map(|(_, to)| to.clone())
}

impl<'a, 'i> Reader<'a, 'i> {
    /// The colour written in `node` (`<solidFill>` and the like). What is seen through is mixed with white, which is nearly
    /// always behind.
    fn color(&self, node: Node) -> Option<Rgb> {
        self.see_through(node).map(|(c, a)| toned(c, 1.0 - f64::from(a)))
    }

    /// The colour, and how much it hides.
    fn see_through(&self, node: Node) -> Option<(Rgb, f32)> {
        let c = node.children().find(|c| matches!(c.tag_name().name(), "srgbClr" | "schemeClr" | "sysClr" | "prstClr"))?;
        let val = c.attribute("val").unwrap_or_default();
        let mut out = match c.tag_name().name() {
            "srgbClr" => rgb(val)?,
            "sysClr" => rgb(c.attribute("lastClr").unwrap_or("000000"))?,
            "prstClr" => match val {
                "white" => [255; 3],
                "red" => [255, 0, 0],
                "blue" => [0, 0, 255],
                "green" => [0, 128, 0],
                "gray" | "grey" => [128; 3],
                _ => [0; 3],
            },
            _ => *self.colors.get(self.names.get(val).map_or(val, String::as_str)).or(self.colors.get(match val {
                "tx1" => "dk1",
                "bg1" => "lt1",
                "tx2" => "dk2",
                "bg2" => "lt2",
                val => val,
            }))?,
        };
        let mut hides = 1.0;
        for change in c.children().filter(Node::is_element) {
            let k = f64::from(n(change, "val", 100_000.0).unwrap_or(1.0));
            out = match change.tag_name().name() {
                // Darker, or lighter with the `lumOff` that goes with it.
                "lumMod" | "shade" => toned(out, k - 1.0),
                "tint" => toned(out, 1.0 - k),
                "lumOff" => out.map(|v| (f64::from(v) + 255.0 * k).min(255.0) as u8),
                "alpha" => {
                    hides = k.clamp(0.0, 1.0) as f32;
                    out
                }
                _ => out,
            };
        }
        Some((out, hides))
    }

    /// The fill in the properties `node`: a gradient is its first colour.
    fn fill(&self, node: Node) -> Option<Rgb> {
        child(node, "solidFill").or(down(node, &["gradFill", "gsLst", "gs"])).and_then(|n| self.color(n))
    }

    fn shapes(
        &self,
        tree: Node<'a, 'i>,
        links: &HashMap<String, (String, String)>,
        turn: Turn,
        own: bool,
        out: &mut Vec<Item>,
        depth: u32,
    ) {
        if depth > DEEPEST {
            return;
        }
        for node in tree.children() {
            match node.tag_name().name() {
                "sp" | "cxnSp" => self.shape(node, links, turn, own, out),
                "pic" => {
                    let (Some(place), Some(what)) = (self.place(node, turn), picture(node, links)) else { continue };
                    out.push(Item { place, fill: None, line: None, shape: Shape::Square, what, title: false });
                }
                "grpSp" => {
                    let Some(x) = down(node, &["grpSpPr", "xfrm"]) else {
                        self.shapes(node, links, turn, own, out, depth + 1);
                        continue;
                    };
                    let pair = |name: &str, a: &str, b: &str| child(x, name).and_then(|c| Some([n(c, a, EMU)?, n(c, b, EMU)?]));
                    let (at, size) = (pair("off", "x", "y").unwrap_or_default(), pair("ext", "cx", "cy").unwrap_or([1.0; 2]));
                    let (from, room) = (pair("chOff", "x", "y").unwrap_or(at), pair("chExt", "cx", "cy").unwrap_or(size));
                    let scale = [0, 1].map(|i| if room[i] > 0.0 { size[i] / room[i] } else { 1.0 });
                    let inner = Turn {
                        scale: [0, 1].map(|i| turn.scale[i] * scale[i]),
                        shift: [0, 1].map(|i| turn.shift[i] + turn.scale[i] * (at[i] - from[i] * scale[i])),
                    };
                    self.shapes(node, links, inner, own, out, depth + 1);
                }
                "graphicFrame" => {
                    let Some(place) = child(node, "xfrm").and_then(|x| rect(x, turn)) else { continue };
                    let Some(data) = down(node, &["graphic", "graphicData"]) else { continue };
                    let what = match child(data, "tbl") {
                        Some(table) => self.table(table),
                        None => What::Other(if data.attribute("uri").is_some_and(|u| u.contains("chart")) { "Chart" } else { "Drawing" }),
                    };
                    out.push(Item { place, fill: None, line: None, shape: Shape::Square, what, title: false });
                }
                // A newer thing and what to show in its place.
                "AlternateContent" => {
                    // For a box with an equation, the other is only a picture of its words.
                    let said = |n: &Node| n.descendants().any(|t| is(&t, "t") && t.text().is_some_and(|t| !t.trim().is_empty()));
                    let (new, old) = (child(node, "Choice"), child(node, "Fallback"));
                    if let Some(choice) = new.filter(|n| said(n) && !old.is_some_and(|o| said(&o))).or(old).or(new) {
                        let from = out.len();
                        self.shapes(choice, links, turn, own, out, depth + 1);
                        // Words that are in both: changed in one, PowerPoint would go on showing the other.
                        if old.is_some_and(|o| said(&o)) {
                            lock(&mut out[from..]);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The same placeholder in the layout, then in the master.
    fn parents(&self, node: Node) -> Vec<Node<'a, 'i>> {
        let Some(ph) = holder(node) else { return vec![] };
        let kind = |p: Node| {
            match p.attribute("type").unwrap_or("body") {
                "ctrTitle" => "title",
                "subTitle" | "obj" => "body",
                kind => kind,
            }
            .to_owned()
        };
        let mut found = vec![];
        for (i, below) in self.below.iter().enumerate() {
            let Some(tree) = down(below.xml, &["cSld", "spTree"]) else { continue };
            let all: Vec<_> = tree.children().filter_map(|s| Some((s, holder(s)?))).collect();
            let same = all.iter().find(|(_, p)| i == 0 && p.attribute("idx").is_some() && p.attribute("idx") == ph.attribute("idx"));
            found.extend(same.or(all.iter().find(|(_, p)| kind(*p) == kind(ph))).map(|(s, _)| *s));
        }
        found
    }

    fn place(&self, node: Node, turn: Turn) -> Option<[f32; 4]> {
        let own = down(node, &["spPr", "xfrm"]).and_then(|x| rect(x, turn));
        own.or_else(|| self.parents(node).into_iter().find_map(|p| rect(down(p, &["spPr", "xfrm"])?, turn)))
    }

    fn shape(&self, node: Node<'a, 'i>, links: &HashMap<String, (String, String)>, turn: Turn, own: bool, out: &mut Vec<Item>) {
        let ph = holder(node);
        // The layout's own placeholders are where the slide's go, not something to draw.
        if !own && ph.is_some() {
            return;
        }
        let hidden = node.children().filter_map(|c| child(c, "cNvPr")).any(|c| c.attribute("hidden") == Some("1"));
        let Some(place) = self.place(node, turn).filter(|_| !hidden) else { return };
        let parents = self.parents(node);
        let props = child(node, "spPr");
        let style = |name: &str| down(node, &["style", name]).filter(|s| s.attribute("idx") != Some("0")).and_then(|s| self.color(s));
        let has = |p: Node, names: &[&str]| p.children().any(|c| names.contains(&c.tag_name().name()));
        const FILLS: [&str; 4] = ["solidFill", "gradFill", "noFill", "blipFill"];
        let filled = props.into_iter().chain(parents.iter().filter_map(|p| child(*p, "spPr"))).find(|p| has(*p, &FILLS));
        if let Some(what) = props.and_then(|p| picture(p, links)) {
            out.push(Item { place, fill: None, line: None, shape: Shape::Square, what, title: false });
        }
        let solid = |p: Node| match child(p, "solidFill") {
            Some(solid) => self.see_through(solid),
            None => self.fill(p).map(|c| (c, 1.0)),
        };
        let fill = filled.map_or_else(|| style("fillRef").map(|c| (c, 1.0)), solid);
        let line = match props.and_then(|p| child(p, "ln")) {
            Some(l) if has(l, &["noFill"]) => None,
            Some(l) => self.fill(l).or_else(|| style("lnRef")).map(|c| (c, n(l, "w", EMU).unwrap_or(0.75))),
            None => style("lnRef").map(|c| (c, 0.75)),
        };
        let quarters = props.and_then(|p| child(p, "xfrm")).map_or(0, quarters);
        // A quarter turn makes it go up instead of down.
        let flip = (quarters % 2 == 1)
            != props
                .and_then(|p| child(p, "xfrm"))
                .is_some_and(|x| (x.attribute("flipV") == Some("1")) != (x.attribute("flipH") == Some("1")));
        let shape = match props.and_then(|p| child(p, "prstGeom")).and_then(|g| g.attribute("prst")).unwrap_or("rect") {
            "ellipse" => Shape::Ellipse,
            "line" | "straightConnector1" => Shape::Line(flip),
            kind if kind.starts_with("round") || kind.starts_with("wedgeRound") => Shape::Round,
            _ if is(&node, "cxnSp") => Shape::Line(flip),
            // shortcut: other shapes (arrows, stars) are drawn as their box, give them their own once one is missed.
            _ => Shape::Square,
        };
        let title = ph.is_some_and(|p| matches!(p.attribute("type"), Some("title" | "ctrTitle")));
        let mut text = child(node, "txBody").map(|body| self.text(node, body, &parents, style("fontRef")));
        if let Some(text) = &mut text {
            text.turn = (text.turn + quarters) % 4;
            text.hint = match ph.map(|p| p.attribute("type").unwrap_or("obj")) {
                Some("title" | "ctrTitle") => "Click to add title",
                Some("obj" | "body" | "subTitle") => "Click to add text",
                _ => "",
            };
        }
        let what = match text.filter(|t| !t.is_empty() || !t.hint.is_empty()) {
            Some(text) => What::Text(text),
            None if fill.is_none() && line.is_none() => return,
            None => What::Nothing,
        };
        out.push(Item { place, fill, line, shape, what, title });
    }

    fn text(&self, node: Node<'a, 'i>, body: Node<'a, 'i>, parents: &[Node<'a, 'i>], color: Option<Rgb>) -> Text {
        let ph = holder(node).map(|p| p.attribute("type").unwrap_or("body"));
        let master = self.below.last().and_then(|m| child(m.xml, "txStyles"));
        let styles = master.and_then(|s| {
            child(
                s,
                match ph {
                    Some("title" | "ctrTitle") => "titleStyle",
                    Some("body" | "subTitle" | "obj") => "bodyStyle",
                    _ => "otherStyle",
                },
            )
        });
        let bodies = || std::iter::once(body).chain(parents.iter().filter_map(|p| child(*p, "txBody")));
        // Where the look of a level is written, the nearest first.
        let lists: Vec<Node> = bodies().filter_map(|b| child(b, "lstStyle")).chain(styles).chain(self.default).collect();
        let props: Vec<Node> = bodies().filter_map(|b| child(b, "bodyPr")).collect();
        let first = |name: &str| props.iter().find_map(|p| p.attribute(name));
        let inset = |name: &str, or: f32| props.iter().find_map(|p| n(*p, name, EMU)).unwrap_or(or);
        let shrunk = child(body, "bodyPr").and_then(|p| child(p, "normAutofit"));
        let scale = shrunk.and_then(|a| n(a, "fontScale", 100_000.0)).unwrap_or(1.0);
        let anchor = match first("anchor") {
            Some("ctr") => 0.5,
            Some("b") => 1.0,
            _ => 0.0,
        };
        let mut out = Text {
            anchor,
            margin: [inset("lIns", 7.2), inset("tIns", 3.6), inset("rIns", 7.2), inset("bIns", 3.6)],
            wrap: first("wrap") != Some("none"),
            turn: match first("vert") {
                Some("vert" | "eaVert") => 1,
                Some("vert270") => 3,
                _ => 0,
            },
            number: !body.descendants().any(|n| is(&n, "r"))
                && body.descendants().any(|n| is(&n, "fld") && n.attribute("type") == Some("slidenum")),
            ..Default::default()
        };
        for p in body.children().filter(|n| is(n, "p")) {
            let own = child(p, "pPr");
            let level = own.and_then(|o| o.attribute("lvl")).and_then(|l| l.parse::<usize>().ok()).unwrap_or(0).min(8);
            let level_name = format!("lvl{}pPr", level + 1);
            let levels: Vec<Node> = own.into_iter().chain(lists.iter().filter_map(|l| child(*l, &level_name))).collect();
            let get = |name: &str| levels.iter().find_map(|l| l.attribute(name));
            let looks: Vec<Node> = levels.iter().filter_map(|l| child(*l, "defRPr")).collect();
            let letters = |own: Option<Node>, text: String| {
                let all = || own.into_iter().chain(looks.iter().copied());
                let range = |n: Option<Node>| n.map(|n| n.range()).unwrap_or_default();
                Letters {
                    text,
                    props: range(own),
                    link: range(own.and_then(|r| child(r, "hlinkClick"))),
                    size: all().find_map(|r| n(r, "sz", 100.0)).unwrap_or(18.0) * scale,
                    bold: all().find_map(|r| r.attribute("b")).is_some_and(|b| b != "0"),
                    italic: all().find_map(|r| r.attribute("i")).is_some_and(|b| b != "0"),
                    underline: all().find_map(|r| r.attribute("u")).is_some_and(|u| u != "none"),
                    color: own.and_then(|r| self.fill(r)).or(color).or_else(|| looks.iter().find_map(|r| self.fill(*r))).unwrap_or_else(
                        || {
                            let name = self.names.get("tx1").map_or("dk1", String::as_str);
                            self.colors.get(name).copied().unwrap_or([0; 3])
                        },
                    ),
                    ..Default::default()
                }
            };
            let range = |name: &str| child(p, name).map(|n| n.range()).unwrap_or_default();
            let blank = letters(child(p, "endParaRPr"), String::new());
            let sign = levels.iter().find_map(|l| l.children().find(|c| matches!(c.tag_name().name(), "buNone" | "buChar" | "buAutoNum")));
            let mut line = Line {
                align: match get("algn") {
                    Some("ctr") => 0.5,
                    Some("r") => 1.0,
                    _ => 0.0,
                },
                level,
                sign: String::new(),
                indent: levels.iter().find_map(|l| n(*l, "marL", EMU)).unwrap_or(0.0),
                before: 0.0,
                letters: vec![],
                size: blank.size,
                blank,
                bullet: match sign.map(|s| (s, s.tag_name().name())) {
                    Some((s, "buChar")) => {
                        // Points drawn with a symbol font are other letters elsewhere.
                        let c = s.attribute("char").unwrap_or("•");
                        Bullet::Sign(if c.chars().all(|c| "•–-—◦▪■○●►".contains(c)) { c } else { "•" }.to_owned())
                    }
                    Some((s, "buAutoNum")) => Bullet::Number {
                        from: s.attribute("startAt").and_then(|a| a.parse::<usize>().ok()).unwrap_or(1).min(32767),
                        alpha: s.attribute("type").is_some_and(|t| t.starts_with("alpha")),
                    },
                    _ => Bullet::None,
                },
                space: [0.0; 2],
                place: p.range(),
                props: range("pPr"),
                end: range("endParaRPr"),
                changed: false,
            };
            for run in p.children().filter(Node::is_element) {
                let name = run.tag_name().name();
                let text = match name {
                    "pPr" | "endParaRPr" => continue,
                    // A line end in the XML is a space.
                    "r" | "fld" => child(run, "t").and_then(|t| t.text()).unwrap_or_default().replace(['\n', '\r'], " "),
                    "br" => "\n".into(),
                    // shortcut: an equation is named, not written out: read it as Word's are once one is missed.
                    "m" => "[equation]".into(),
                    _ => String::new(),
                };
                let whole = !matches!(name, "r" | "br");
                line.letters.push(Letters { place: run.range(), whole, ..letters(child(run, "rPr"), text) });
            }
            line.letters.retain(|l| l.whole || !l.text.is_empty());
            if let Some(first) = line.letters.first() {
                line.size = first.size;
            }
            let space = |name: &str| {
                let s = levels.iter().find_map(|l| child(*l, name))?;
                child(s, "spcPts")
                    .and_then(|p| n(p, "val", 100.0))
                    .or(child(s, "spcPct").and_then(|p| n(p, "val", 100_000.0)).map(|k| k * line.size))
            };
            line.space = ["spcBef", "spcAft"].map(|name| space(name).unwrap_or(0.0));
            out.paragraphs.push(p.range());
            out.lines.push(line);
        }
        out.settle();
        out
    }

    fn table(&self, table: Node<'a, 'i>) -> What {
        let widths = child(table, "tblGrid").map(|g| g.children().filter_map(|c| n(c, "w", EMU)).collect()).unwrap_or_default();
        let styled = down(table, &["tblPr", "tableStyleId"]).is_some();
        let headed = child(table, "tblPr").and_then(|p| p.attribute("firstRow")) == Some("1");
        let mut rows = vec![];
        for (r, row) in table.children().filter(|n| is(n, "tr")).enumerate() {
            let mut cells = vec![];
            for cell in row.children().filter(|n| is(n, "tc")) {
                let props = child(cell, "tcPr");
                let own = props.is_some_and(|p| p.children().any(|c| matches!(c.tag_name().name(), "solidFill" | "noFill" | "gradFill")));
                // The style most tables have (their own is in another file): the head in the theme's colour.
                let head = styled && headed && r == 0;
                let fill = match (own, head) {
                    (true, _) => props.and_then(|p| self.fill(p)),
                    (_, true) => self.colors.get("accent1").copied(),
                    _ => None,
                };
                // On a light colour of its own, white would not be read.
                let color = (head && (!own || fill.is_some_and(is_dark))).then_some([255; 3]);
                let mut text = child(cell, "txBody").map(|b| self.text(cell, b, &[], color)).unwrap_or_default();
                if head {
                    text.lines.iter_mut().flat_map(|l| l.letters.iter_mut().chain([&mut l.blank])).for_each(|l| l.bold = true);
                }
                if let Some(p) = props {
                    let inset = |name: &str, or: f32| n(p, name, EMU).unwrap_or(or);
                    text.margin = [inset("marL", 7.2), inset("marT", 3.6), inset("marR", 7.2), inset("marB", 3.6)];
                    text.anchor = match p.attribute("anchor") {
                        Some("ctr") => 0.5,
                        Some("b") => 1.0,
                        _ => 0.0,
                    };
                }
                let span = ["gridSpan", "rowSpan"].map(|a| cell.attribute(a).and_then(|v| v.parse().ok()).unwrap_or(1).max(1));
                let under = ["hMerge", "vMerge"].iter().any(|a| matches!(cell.attribute(*a), Some("1" | "true")));
                cells.push(TableCell { text, fill, span, under });
            }
            rows.push((n(row, "h", EMU).unwrap_or(20.0), cells));
        }
        What::Table { widths, rows }
    }
}

fn holder<'a, 'i>(node: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    node.children().filter(|c| c.tag_name().name().starts_with("nv")).find_map(|c| down(c, &["nvPr", "ph"]))
}

fn rect(node: Node, turn: Turn) -> Option<[f32; 4]> {
    let (off, ext) = (child(node, "off")?, child(node, "ext")?);
    let (x, y, w, h) = (n(off, "x", EMU)?, n(off, "y", EMU)?, n(ext, "cx", EMU)?, n(ext, "cy", EMU)?);
    // On its side, around its middle.
    let (x, y, w, h) = if quarters(node) % 2 == 1 { (x + (w - h) / 2.0, y + (h - w) / 2.0, h, w) } else { (x, y, w, h) };
    Some([x * turn.scale[0] + turn.shift[0], y * turn.scale[1] + turn.shift[1], w * turn.scale[0], h * turn.scale[1]])
}

impl Text {
    fn plain(&self) -> Vec<String> {
        let line = |l: &Line| {
            let text: String = l.letters.iter().map(|r| r.text.replace('\n', " ")).collect();
            let sign = if l.sign.is_empty() { "" } else { "- " };
            format!("{}{sign}{}", "  ".repeat(if sign.is_empty() { 0 } else { l.level }), text.trim())
        };
        self.lines.iter().map(line).filter(|l| !l.trim_matches([' ', '-']).is_empty()).collect()
    }
}

/// The slides for Pi, written as they would be to make them.
pub fn text(deck: &Deck) -> String {
    let mut out = String::new();
    for (i, slide) in deck.slides.iter().enumerate() {
        let title =
            slide.items.iter().find_map(|s| if let (true, What::Text(t)) = (s.title, &s.what) { Some(t.plain().join(" ")) } else { None });
        out.push_str(&format!("## {}{}\n", title.unwrap_or_default(), if i == 0 { " (slide 1)".into() } else { format!(" ({})", i + 1) }));
        for item in slide.items.iter().filter(|s| !s.title) {
            match &item.what {
                // Said above already.
                What::Text(text) if text.number => {}
                What::Text(text) => {
                    for line in text.plain() {
                        out.push_str(&line);
                        out.push('\n');
                    }
                }
                What::Table { rows, .. } => {
                    let rows: Vec<Vec<String>> =
                        rows.iter().map(|(_, cells)| cells.iter().map(|c| c.text.plain().join(" ")).collect()).collect();
                    out.push_str(&super::word::markdown_table(&rows));
                    out.push('\n');
                }
                What::Picture(..) => out.push_str("[picture]\n"),
                What::Other(name) => out.push_str(&format!("[{}]\n", name.to_lowercase())),
                What::Nothing => {}
            }
        }
        if !slide.notes.is_empty() {
            out.push_str(&format!("Notes: {}\n", slide.notes));
        }
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------- editing

impl Line {
    fn count(&self) -> usize {
        self.letters.iter().map(|l| l.text.chars().count()).sum()
    }

    /// Makes `at`, a place between two letters, the start of one of its `letters`: which one.
    fn cut(&mut self, mut at: usize) -> usize {
        for i in 0..self.letters.len() {
            let l = &mut self.letters[i];
            let count = l.text.chars().count();
            if at == 0 && count > 0 {
                return i;
            }
            if at < count {
                let byte = l.text.char_indices().nth(at).map_or(0, |(byte, _)| byte);
                l.place = 0..0;
                let rest = Letters { text: l.text.split_off(byte), ..l.clone() };
                self.letters.insert(i + 1, rest);
                return i + 1;
            }
            at -= count;
        }
        self.letters.len()
    }

    /// Puts `words` at `at`, with the look of the letters beside, or that of `lost`.
    fn put(&mut self, at: usize, words: &str, lost: Option<&Letters>) {
        if words.is_empty() {
            return;
        }
        let i = self.cut(at);
        let (before, after) = self.letters.split_at(i);
        // A line break has a look too, which nobody sees.
        let seen = |l: &&Letters| !l.text.is_empty() && l.text != "\n";
        let look = (before.last().filter(seen)).or(after.first().filter(seen)).or(before.iter().rev().find(seen));
        let look = lost.or(look).or(after.iter().find(seen)).unwrap_or(&self.blank);
        let within = before.last().zip(after.first()).is_some_and(|(b, a)| b.link == a.link && !b.unlinked && !a.unlinked);
        let unlinked = !look.link.is_empty() && (look.unlinked || (!within && lost.is_none()));
        let new = Letters { text: words.to_owned(), whole: false, place: 0..0, unlinked, ..look.clone() };
        self.letters.insert(i, new);
        self.join();
        self.changed = true;
    }

    /// Letters of one look in one piece again.
    fn join(&mut self) {
        let free = |l: &Letters| !l.whole && l.text != "\n";
        self.letters.dedup_by(|b, a| {
            let new = a.place.is_empty() || b.place.is_empty();
            let same = new && free(a) && free(b) && a.props == b.props && a.set == b.set && a.unlinked == b.unlinked;
            if same {
                a.text.push_str(&b.text);
                a.place = 0..0;
            }
            same
        });
    }

    /// It lost `gone`: with nothing left, what is typed next looks as they did.
    fn lost(&mut self, gone: &[Letters]) {
        self.changed = true;
        self.join();
        if self.count() == 0
            && let Some(look) = gone.iter().find(|l| !l.text.is_empty() && l.text != "\n")
        {
            self.blank = Letters { text: String::new(), whole: false, place: 0..0, unlinked: true, ..look.clone() };
        }
    }

    /// It as the file holds it; `xml`: its slide as read.
    fn xml(&self, xml: &str) -> String {
        let open = tag(&xml[self.place.clone()]);
        let name = open[1..].split(|c: char| c.is_whitespace() || matches!(c, '/' | '>')).next().unwrap_or_default();
        // `a:` nearly always, but the file chooses.
        let ns = &name[..name.len() - 1];
        let mut out = format!("{}>{}", open.trim_end_matches('>').trim_end_matches('/'), &xml[self.props.clone()]);
        for l in &self.letters {
            if !l.place.is_empty() {
                out.push_str(&xml[l.place.clone()]);
            } else if l.text == "\n" {
                out.push_str(&format!("<{ns}br>{}</{ns}br>", l.props(xml, ns, "rPr")));
            } else {
                out.push_str(&format!("<{ns}r>{}<{ns}t>{}</{ns}t></{ns}r>", l.props(xml, ns, "rPr"), escape(&l.text)));
            }
        }
        if self.end.is_empty() && self.count() == 0 {
            out.push_str(&self.blank.props(xml, ns, "endParaRPr"));
        } else {
            out.push_str(&xml[self.end.clone()]);
        }
        out + &format!("</{name}>")
    }
}

impl Letters {
    /// Its properties, as the element `name`.
    fn props(&self, xml: &str, ns: &str, name: &str) -> String {
        let mut raw = xml[self.props.clone()].to_owned();
        if self.unlinked && !self.link.is_empty() {
            raw.replace_range(self.link.start - self.props.start..self.link.end - self.props.start, "");
        }
        let open = tag(&raw);
        let inner = open.trim_end_matches('>').trim_end_matches('/');
        let mut attributes = inner[inner.find(char::is_whitespace).unwrap_or(inner.len())..].to_owned();
        let children = if open.ends_with("/>") { "" } else { &raw[open.len()..raw.rfind("</").unwrap_or(open.len())] };
        for (name, on, [yes, no]) in [("b", self.set[0], ["1", "0"]), ("i", self.set[1], ["1", "0"]), ("u", self.set[2], ["sng", "none"])] {
            if let Some(on) = on {
                attributes = format!(r#"{} {name}="{}""#, without(&attributes, name).trim_end(), if on { yes } else { no });
            }
        }
        match (attributes.is_empty(), children.is_empty()) {
            (true, true) => String::new(),
            (_, true) => format!("<{ns}{name}{attributes}/>"),
            _ => format!("<{ns}{name}{attributes}>{children}</{ns}{name}>"),
        }
    }

    fn sign(&mut self, which: usize) -> &mut bool {
        [&mut self.bold, &mut self.italic, &mut self.underline].into_iter().nth(which).expect("one of three")
    }
}

/// The tag `xml` starts with.
fn tag(xml: &str) -> &str {
    let mut quote = None;
    for (i, b) in xml.bytes().enumerate() {
        match (quote, b) {
            (None, b'>') => return &xml[..=i],
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            _ => {}
        }
    }
    xml
}

/// The `attributes` of a tag without the one called `name`.
fn without(attributes: &str, name: &str) -> String {
    let (mut out, mut rest) = (String::new(), attributes);
    while let Some((before, after)) = rest.split_once('=')
        && let Some(open) = after.find(['"', '\''])
        && let Some(close) = after[open + 1..].find(&after[open..=open])
    {
        let end = before.len() + open + close + 3;
        if before.trim() != name {
            out.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    out + rest
}

impl Text {
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|l| l.count() == 0)
    }

    // shortcut: words on their side are not changed here, turn the editor too once one is missed.
    pub fn is_editable(&self) -> bool {
        self.turn == 0 && !self.paragraphs.is_empty()
    }

    /// Its letters, each at the place `insert` and `delete` count by: a line ends with `\n`, a break in one is `\v`.
    pub fn string(&self) -> String {
        let line = |l: &Line| l.letters.iter().map(|l| l.text.replace('\n', "\u{b}")).collect::<String>();
        self.lines.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// The line `at` is in, and how far in it.
    fn find(&self, mut at: usize) -> (usize, usize) {
        for (i, line) in self.lines.iter().enumerate() {
            let count = line.count();
            if at <= count {
                return (i, at);
            }
            at -= count + 1;
        }
        (self.lines.len() - 1, self.lines.last().map_or(0, Line::count))
    }

    /// `range`, with all of a field or an equation it ends in.
    fn whole(&self, range: Range<usize>) -> Range<usize> {
        let (mut out, mut at) = (range.clone(), 0);
        for line in &self.lines {
            for l in &line.letters {
                let end = at + l.text.chars().count();
                if l.whole && at < range.start && range.start < end {
                    out.start = at;
                }
                if l.whole && at < range.end && range.end < end {
                    out.end = end;
                }
                at = end;
            }
            at += 1;
        }
        out
    }

    /// Puts plain `words` at `at`; how far the cursor goes. In a field, they go after it.
    pub fn insert(&mut self, at: usize, words: &str) -> usize {
        let place = self.whole(at..at).end;
        let (mut i, mut x) = self.find(place);
        let mut to = place;
        let lost = self.lost.take().filter(|(at, _)| *at == place).map(|(_, look)| look);
        for (n, line) in words.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
            if n > 0 {
                let at = self.lines[i].cut(x);
                let rest = self.lines[i].letters.split_off(at);
                let mut new = Line { letters: rest, changed: true, ..self.lines[i].clone() };
                if new.count() == 0 {
                    new.lost(&self.lines[i].letters.last().cloned().into_iter().collect::<Vec<_>>());
                } else {
                    self.lines[i].lost(&new.letters);
                }
                (i, x, to) = (i + 1, 0, to + 1);
                self.lines.insert(i, new);
            }
            for (n, words) in line.split('\u{b}').enumerate() {
                if n > 0 {
                    self.lines[i].put(x, "\n", lost.as_ref());
                    (x, to) = (x + 1, to + 1);
                }
                let words: String = words.chars().filter(|c| !c.is_control() || *c == '\t').collect();
                self.lines[i].put(x, &words, lost.as_ref());
                let count = words.chars().count();
                (x, to) = (x + count, to + count);
            }
        }
        self.lost = lost.map(|look| (to, look));
        self.settle();
        to - at
    }

    /// Takes the letters of `range` out; where the cursor goes.
    // shortcut: letters joined to another line keep the look they had until the file is read again, though what they do not
    // set themselves is then that line's.
    pub fn delete(&mut self, range: Range<usize>) -> usize {
        if range.is_empty() {
            return range.start;
        }
        let range = self.whole(range);
        let ((i, x), (j, y)) = (self.find(range.start), self.find(range.end));
        let look = |gone: &[Letters]| gone.iter().find(|l| !l.text.is_empty() && l.text != "\n").map(|l| (range.start, l.clone()));
        if i == j {
            let line = &mut self.lines[i];
            let (from, to) = (line.cut(x), line.cut(y));
            // What Pier does not know, and so does not show, stays.
            let (gone, kept): (Vec<_>, Vec<_>) = line.letters.drain(from..to).partition(|l| !l.text.is_empty());
            line.letters.splice(from..from, kept);
            self.lost = look(&gone);
            if !gone.is_empty() {
                line.lost(&gone);
            }
        } else {
            let mut last = self.lines.drain(i + 1..=j).next_back().expect("j is after i");
            let to = last.cut(y);
            let rest = last.letters.split_off(to);
            let line = &mut self.lines[i];
            let from = line.cut(x);
            let gone = line.letters.split_off(from);
            self.lost = look(&gone);
            if x == 0 && !rest.is_empty() {
                // Only lines before it went: it stays what it was.
                last.letters.retain(|l| l.text.is_empty());
                last.letters.extend(rest);
                last.changed |= y > 0;
                *line = last;
            } else {
                line.letters.extend(rest);
                line.lost(&gone);
            }
        }
        self.settle();
        range.start
    }

    /// Puts other `lines` in place of its own, which go there.
    pub fn swap(&mut self, lines: &mut Vec<Line>) {
        std::mem::swap(&mut self.lines, lines);
        self.lost = None;
    }

    /// Makes the letters of `range` bold (0), italic (1) or underlined (2), or not any more when they all are.
    pub fn restyle(&mut self, range: Range<usize>, which: usize) {
        let range = self.whole(range);
        let ((i, x), (j, y)) = (self.find(range.start), self.find(range.end));
        let mut chosen = vec![];
        for (n, line) in self.lines.iter_mut().enumerate().take(j + 1).skip(i) {
            let from = if n == i { line.cut(x) } else { 0 };
            let to = if n == j { line.cut(y) } else { line.letters.len() };
            chosen.extend((from..to).map(|l| (n, l)).filter(|(_, l)| !line.letters[*l].whole && line.letters[*l].text != "\n"));
        }
        let on = !chosen.iter().all(|(n, l)| *self.lines[*n].letters[*l].sign(which));
        for (n, l) in chosen {
            let line = &mut self.lines[n];
            let letters = &mut line.letters[l];
            *letters.sign(which) = on;
            letters.set[which] = Some(on);
            letters.place = 0..0;
            line.changed = true;
        }
        self.lines[i..=j].iter_mut().for_each(Line::join);
    }

    /// The numbers, and the rooms between: they depend on the lines before.
    fn settle(&mut self) {
        let mut counts = [0usize; 9];
        // The room the last line leaves after it.
        let mut after = 0.0;
        for line in &mut self.lines {
            if let Some(first) = line.letters.first() {
                line.size = first.size;
            }
            line.before = line.space[0] + std::mem::replace(&mut after, line.space[1]);
            counts[line.level + 1..].fill(0);
            let count = &mut counts[line.level];
            line.sign = match &line.bullet {
                Bullet::Sign(sign) if line.count() > 0 => sign.clone(),
                Bullet::Number { from, alpha } if line.count() > 0 => {
                    *count = (*count).max(from.saturating_sub(1)) + 1;
                    if *alpha { format!("{}.", (b'a' + ((*count - 1) % 26) as u8) as char) } else { format!("{count}.") }
                }
                _ => {
                    *count = 0;
                    String::new()
                }
            };
        }
    }
}

/// `file`, which `deck` was read from, with the words changed since: only the paragraphs that hold them are written again.
// shortcut: the picture some files keep of a box for older programs (an equation's) stays the old one, PowerPoint makes it again.
pub fn save(deck: &Deck, file: &[u8]) -> Result<Vec<u8>, String> {
    let zip = Zip::new(file.to_vec())?;
    let mut parts = vec![];
    for slide in &deck.slides {
        let mut texts: Vec<&Text> = vec![];
        for item in &slide.items {
            match &item.what {
                What::Text(text) => texts.push(text),
                What::Table { rows, .. } => texts.extend(rows.iter().flat_map(|(_, cells)| cells).map(|c| &c.text)),
                _ => {}
            }
        }
        texts.retain(|t| !t.paragraphs.is_empty() && (t.lines.len() != t.paragraphs.len() || t.lines.iter().any(|l| l.changed)));
        if texts.is_empty() {
            continue;
        }
        texts.sort_by_key(|t| t.paragraphs[0].start);
        let xml = zip.text(&slide.part).ok_or("The file is damaged.")?;
        let (mut out, mut at) = (String::new(), 0);
        for text in texts {
            // The lines are in the order of the paragraphs they come from.
            let mut lines = text.lines.iter().peekable();
            for p in &text.paragraphs {
                out.push_str(&xml[at..p.start]);
                while let Some(line) = lines.next_if(|l| l.place == *p) {
                    if line.changed { out.push_str(&line.xml(&xml)) } else { out.push_str(&xml[p.clone()]) }
                }
                at = p.end;
            }
        }
        out.push_str(&xml[at..]);
        // Rather not saved than damaged.
        parse(&out).map_err(|_| "Pier could not write this edit")?;
        parts.push((slide.part.as_str(), Some(out.into_bytes())));
    }
    Ok(zip.with(&parts))
}

// ----------------------------------------------------------------------------------------------------------------- making

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#;
const TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
/// The slide, in points, and its margin.
const WIDE: f64 = 960.0;
const HIGH: f64 = 540.0;
const EDGE: f64 = 52.0;
/// Where the text starts under the title, and where it ends.
const TOP: f64 = 112.0;
const BOTTOM: f64 = 496.0;

fn emu(points: f64) -> i64 {
    (points * 12700.0).round() as i64
}

/// A slide to be: its title, what is on it, and whether it opens a part.
#[derive(Default)]
struct Page<'a> {
    title: Words,
    opens: bool,
    blocks: Vec<&'a Block>,
}

/// `#` opens a part, `##` and a line across start a slide.
fn pages(blocks: &[Block]) -> Vec<Page<'_>> {
    let mut out: Vec<Page> = vec![];
    // After a line across: the next heading titles that slide.
    let mut fresh = false;
    for block in blocks {
        match block {
            Block::Rule | Block::PageBreak => {
                if out.last().is_some_and(|p| !p.blocks.is_empty() || !p.title.is_empty()) {
                    out.push(Page::default());
                }
                fresh = true;
                continue;
            }
            Block::Heading(level @ (1 | 2), words) => {
                if !fresh || out.last().is_none_or(|p| !p.title.is_empty() || !p.blocks.is_empty()) {
                    out.push(Page::default());
                }
                let page = out.last_mut().unwrap();
                (page.title, page.opens) = (words.clone(), *level == 1);
            }
            block => {
                if out.is_empty() {
                    out.push(Page::default());
                }
                out.last_mut().unwrap().blocks.push(block);
            }
        }
        fresh = false;
    }
    out.retain(|p| !p.title.is_empty() || !p.blocks.is_empty());
    // One that opens a part holds a line or two: with more, it is a slide as the others.
    let lines = |b: &&Block| if let Block::Paragraph(w) = b { lines(w, 22.0, WIDE - 2.0 * EDGE) } else { f64::INFINITY };
    for page in &mut out {
        page.opens &= page.blocks.len() <= 2 && page.blocks.iter().map(lines).sum::<f64>() <= 3.0;
    }
    out
}

#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct Maker<'a> {
    look: &'a Look,
    base: &'a Path,
    left: &'a mut Vec<String>,
    /// The slide being made: its shapes, its links, the number of its next shape.
    out: String,
    links: Vec<(String, String)>,
    id: usize,
    pictures: Vec<(String, Vec<u8>)>,
    /// Its first text is the one PowerPoint's outline shows.
    body: bool,
}

pub fn make(look: &Look, blocks: &[Block], base: &Path, left: &mut Vec<String>) -> Result<Vec<u8>, String> {
    let mut pages = pages(blocks);
    let titled = Block::Paragraph(vec![Run { text: look.subtitle.clone(), ..Default::default() }]);
    if !look.title.is_empty() {
        let blocks = if look.subtitle.is_empty() { vec![] } else { vec![&titled] };
        pages.insert(0, Page { title: vec![Run { text: look.title.clone(), ..Default::default() }], opens: true, blocks });
    }
    if pages.is_empty() {
        return Err("no slide: write each one as a `## Title` line, then its text".into());
    }
    let mut maker = Maker { look, base, left, out: String::new(), links: vec![], id: 2, pictures: vec![], body: true };
    let mut slides = vec![];
    for (i, page) in pages.iter().enumerate() {
        (maker.out, maker.links, maker.id, maker.body) = (String::new(), vec![], 2, true);
        maker.page(page, i + 1);
        slides.push((std::mem::take(&mut maker.out), std::mem::take(&mut maker.links), page.opens));
    }
    let pictures = maker.pictures;
    let (mut types, mut rels, mut ids) = (String::new(), String::new(), String::new());
    let mut files = vec![];
    for (i, (shapes, links, opens)) in slides.iter().enumerate() {
        let n = i + 1;
        types.push_str(&format!(r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#));
        rels.push_str(&format!(r#"<Relationship Id="rId{}" Type="{REL}/slide" Target="slides/slide{n}.xml"/>"#, n + 2));
        ids.push_str(&format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, n + 255, n + 2));
        let bg = if *opens {
            r#"<p:bg><p:bgPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#
        } else {
            ""
        };
        files.push((format!("ppt/slides/slide{n}.xml"), format!(r#"{XML}<p:sld {NS}><p:cSld>{bg}<p:spTree>{TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#).into_bytes()));
        let mut own = format!(r#"{XML}{RELS}<Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#);
        for (k, (kind, to)) in links.iter().enumerate() {
            let mode = if kind == "hyperlink" { r#" TargetMode="External""# } else { "" };
            own.push_str(&format!(r#"<Relationship Id="rId{}" Type="{REL}/{kind}" Target="{}"{mode}/>"#, k + 2, escape(to)));
        }
        own.push_str("</Relationships>");
        files.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), own.into_bytes()));
    }
    let title = pages.first().map(|p| source::plain(&p.title)).unwrap_or_default();
    let mut all = vec![
        ("[Content_Types].xml".to_owned(), format!(r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>{types}</Types>"#).into_bytes()),
        ("_rels/.rels".into(), format!(r#"{XML}{RELS}<Relationship Id="rId1" Type="{REL}/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#).into_bytes()),
        ("docProps/core.xml".into(), core(&title).into_bytes()),
        ("ppt/presentation.xml".into(), format!(r#"{XML}<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{}" cy="{}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#, emu(WIDE), emu(HIGH)).into_bytes()),
        ("ppt/_rels/presentation.xml.rels".into(), format!(r#"{XML}{RELS}<Relationship Id="rId1" Type="{REL}/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId2" Type="{REL}/theme" Target="theme/theme1.xml"/>{rels}</Relationships>"#).into_bytes()),
        ("ppt/slideMasters/slideMaster1.xml".into(), master().into_bytes()),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), format!(r#"{XML}{RELS}<Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}/theme" Target="../theme/theme1.xml"/></Relationships>"#).into_bytes()),
        ("ppt/slideLayouts/slideLayout1.xml".into(), format!(r#"{XML}<p:sldLayout {NS} type="obj"><p:cSld name="Title and content"><p:spTree>{TREE}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#, holders()).into_bytes()),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(), format!(r#"{XML}{RELS}<Relationship Id="rId1" Type="{REL}/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#).into_bytes()),
        ("ppt/theme/theme1.xml".into(), theme_xml(look).into_bytes()),
    ];
    all.extend(files);
    all.extend(pictures.into_iter().map(|(name, bytes)| (format!("ppt/media/{name}"), bytes)));
    Ok(pack(&all))
}

/// The lines `words` take at `size` in a width.
fn lines(words: &[Run], size: f64, width: f64) -> f64 {
    let a_line = (width / (size * 0.5)).max(4.0);
    // Chinese, Japanese and Korean letters are twice as wide.
    let wide = |l: &str| l.chars().map(|c| if c >= '\u{2E80}' { 2.0 } else { 1.0 }).sum::<f64>();
    source::plain(words).split('\n').map(|l| (wide(l) / a_line).ceil().max(1.0)).sum()
}

impl Maker<'_> {
    fn page(&mut self, page: &Page, number: usize) {
        let accent = rgb(self.look.accent()).unwrap_or_default();
        if page.opens {
            let color = if is_dark(accent) { "FFFFFF" } else { "1B232C" };
            let size = if number == 1 { 46.0 } else { 40.0 };
            let words: Vec<&Words> = page.blocks.iter().filter_map(|b| if let Block::Paragraph(w) = b { Some(w) } else { None }).collect();
            let high = lines(&page.title, size, WIDE - 2.0 * EDGE) * size * 1.15;
            let top = (HIGH - high) / 2.0 - if words.is_empty() { 0.0 } else { 26.0 };
            let title = self.line(&page.title, size, color, "", true);
            self.text(Area { x: EDGE, y: top, w: WIDE - 2.0 * EDGE, h: high }, &title, Some("title"), None);
            if !words.is_empty() {
                let text: String = words.iter().map(|w| self.line(w, 22.0, color, "", false)).collect();
                self.text(Area { x: EDGE, y: top + high + 14.0, w: WIDE - 2.0 * EDGE, h: 70.0 }, &text, Some("body"), None);
            }
            return;
        }
        let mut top = TOP;
        if page.title.is_empty() {
            top = EDGE;
        } else {
            let size = if lines(&page.title, 30.0, WIDE - 2.0 * EDGE) > 1.0 { 24.0 } else { 30.0 };
            let title = self.line(&page.title, size, "1B232C", "", true);
            self.text(Area { x: EDGE, y: 36.0, w: WIDE - 2.0 * EDGE, h: 62.0 }, &title, Some("title"), None);
        }
        // Each `###` is a column, what is before the first goes above.
        let is_column = |b: &Block| matches!(b, Block::Heading(3, _));
        let columns = page.blocks.iter().filter(|b| is_column(b)).count();
        let whole = Area { x: EDGE, y: top, w: WIDE - 2.0 * EDGE, h: BOTTOM - top };
        let fits = if (2..=4).contains(&columns) {
            let start = page.blocks.iter().position(|b| is_column(b)).unwrap_or(0);
            let above = &page.blocks[..start];
            let mut area = whole;
            let mut fits = true;
            if !above.is_empty() {
                let high = self.height(above, 18.0, whole.w).min(whole.h / 2.0);
                fits = self.stack(above, Area { h: high, ..whole });
                area = Area { y: whole.y + high + 14.0, h: whole.h - high - 14.0, ..whole };
            }
            let gap = 26.0;
            let wide = (whole.w - gap * (columns as f64 - 1.0)) / columns as f64;
            let mut parts: Vec<Vec<&Block>> = vec![];
            for block in &page.blocks[start..] {
                if is_column(block) {
                    parts.push(vec![]);
                }
                parts.last_mut().unwrap().push(block);
            }
            // One size for all the columns: the one the fullest needs.
            let size = parts.iter().map(|p| self.size(p, wide, area.h)).fold(f64::INFINITY, f64::min);
            for (i, part) in parts.iter().enumerate() {
                fits &= self.stack_at(part, Area { x: area.x + i as f64 * (wide + gap), w: wide, ..area }, size);
            }
            fits
        } else if let ([picture], false) = (
            &page.blocks.iter().copied().filter(|b| matches!(b, Block::Picture { .. })).collect::<Vec<_>>()[..],
            page.blocks.len() == 1 || page.blocks.iter().any(|b| matches!(b, Block::Table(_))),
        ) {
            // Words and one picture: side by side.
            let words: Vec<&Block> = page.blocks.iter().copied().filter(|b| !matches!(b, Block::Picture { .. })).collect();
            self.picture(picture, Area { x: whole.x + whole.w * 0.52, w: whole.w * 0.48, ..whole });
            self.stack(&words, Area { w: whole.w * 0.48, ..whole })
        } else {
            self.stack(&page.blocks, whole)
        };
        if !fits {
            self.left.push(format!("slide {number} holds too much: its text goes past the bottom, cut it in two"));
        }
        self.number(number);
    }

    /// The slide's number, at the bottom right.
    fn number(&mut self, number: usize) {
        let id = self.next();
        self.out.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Number"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0"/><a:lstStyle/><a:p><a:pPr algn="r"/><a:fld id="{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}" type="slidenum"><a:rPr lang="en-US" sz="1100"><a:solidFill><a:srgbClr val="7A8592"/></a:solidFill></a:rPr><a:t>{number}</a:t></a:fld></a:p></p:txBody></p:sp>"#,
            emu(WIDE - EDGE - 60.0), emu(HIGH - 32.0), emu(60.0), emu(16.0)
        ));
    }

    fn next(&mut self) -> usize {
        self.id += 1;
        self.id - 1
    }

    fn link(&mut self, kind: &str, to: &str) -> usize {
        self.links.push((kind.to_owned(), to.to_owned()));
        self.links.len() + 1
    }

    /// A text box; `holder`: the placeholder it is.
    fn text(&mut self, area: Area, paragraphs: &str, holder: Option<&str>, fill: Option<&str>) {
        let id = self.next();
        let (name, ph) = match holder {
            Some("title") => ("Title", r#"<p:ph type="title"/>"#),
            Some(_) => ("Text", r#"<p:ph idx="1"/>"#),
            None => ("Text", ""),
        };
        let (fill, inset) = match fill {
            Some(c) => (format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#), 10.0),
            None => ("<a:noFill/>".into(), 0.0),
        };
        let kind = if holder.is_some() { r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"# } else { r#"<p:cNvSpPr txBox="1"/>"# };
        let anchor = if holder == Some("title") { "ctr" } else { "t" };
        let i = emu(inset);
        self.out.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name} {id}"/>{kind}<p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}</p:spPr><p:txBody><a:bodyPr wrap="square" lIns="{i}" tIns="{i}" rIns="{i}" bIns="{i}" anchor="{anchor}"><a:normAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"#,
            emu(area.x), emu(area.y), emu(area.w), emu(area.h)
        ));
    }

    /// A paragraph; `props`: what goes in its `pPr`, attributes then `>` and children.
    fn line(&mut self, words: &[Run], size: f64, color: &str, props: &str, bold: bool) -> String {
        let (attributes, children) = props.split_once('>').unwrap_or((props, "<a:buNone/>"));
        let level = if attributes.is_empty() { r#"marL="0" indent="0""# } else { attributes };
        let mut out = format!("<a:p><a:pPr {level}>{children}</a:pPr>");
        for run in words {
            let web = run.link.as_deref().filter(|l| ["http://", "https://", "mailto:"].iter().any(|s| l.starts_with(s)));
            let mut signs = String::new();
            for (on, sign) in [(run.bold || bold, r#" b="1""#), (run.italic, r#" i="1""#), (run.strike, r#" strike="sngStrike""#)] {
                signs.push_str(if on { sign } else { "" });
            }
            let mut inner = format!(r#"<a:solidFill><a:srgbClr val="{color}"/></a:solidFill>"#);
            if run.code {
                inner.push_str(r#"<a:latin typeface="Consolas"/><a:cs typeface="Consolas"/>"#);
            }
            if let Some(link) = web {
                let id = self.link("hyperlink", link);
                inner.push_str(&format!(r#"<a:hlinkClick r:id="rId{id}"/>"#));
            }
            for (i, line) in run.text.split('\n').enumerate() {
                if i > 0 {
                    out.push_str("<a:br/>");
                }
                if !line.is_empty() {
                    out.push_str(&format!(
                        r#"<a:r><a:rPr lang="en-US" sz="{}"{signs}>{inner}</a:rPr><a:t>{}</a:t></a:r>"#,
                        (size * 100.0) as i32,
                        escape(line)
                    ));
                }
            }
        }
        out.push_str("</a:p>");
        out
    }

    /// The height `blocks` need with letters of `size`.
    fn height(&self, blocks: &[&Block], size: f64, width: f64) -> f64 {
        let one = |b: &&Block| match b {
            Block::Paragraph(w) | Block::Quote(w) => lines(w, size, width) * size * 1.2 + size * 0.6,
            Block::Heading(_, w) => lines(w, size + 2.0, width) * (size + 2.0) * 1.2 + size * 0.5,
            Block::Item { depth, words, .. } => lines(words, size, width - 20.0 * f64::from(depth + 1)) * size * 1.2 + size * 0.45,
            Block::Table(rows) => self.row_heights(rows, size, width).iter().sum::<f64>() + size,
            Block::Code { text, .. } => {
                text.lines().map(|l| (l.chars().count() as f64 * 0.55 * size * 0.85 / (width - 20.0)).ceil().max(1.0)).sum::<f64>().max(1.0)
                    * size
                    * 0.85
                    * 1.2
                    + 20.0
                    + size * 0.6
            }
            Block::Picture { .. } => 160.0,
            Block::Rule | Block::PageBreak => 0.0,
        };
        blocks.iter().map(one).sum()
    }

    fn row_heights(&self, rows: &[Vec<Words>], size: f64, width: f64) -> Vec<f64> {
        let size = (size - 3.0).max(11.0);
        let wide = shares(rows, rows.iter().map(Vec::len).max().unwrap_or(1).max(1));
        let most = |row: &Vec<Words>| row.iter().zip(&wide).map(|(w, k)| lines(w, size, k * width - 16.0)).fold(1.0, f64::max);
        rows.iter().map(|r| most(r) * size * 1.2 + size * 0.8).collect()
    }

    /// The biggest letters with which `blocks` fit.
    fn size(&self, blocks: &[&Block], width: f64, height: f64) -> f64 {
        [22.0, 20.0, 18.0, 16.0, 14.0].into_iter().find(|s| self.height(blocks, *s, width) <= height).unwrap_or(12.0)
    }

    fn stack(&mut self, blocks: &[&Block], area: Area) -> bool {
        let size = self.size(blocks, area.w, area.h);
        self.stack_at(blocks, area, size)
    }

    /// Puts `blocks` one under the other; false when they go past the area's end.
    fn stack_at(&mut self, blocks: &[&Block], area: Area, size: f64) -> bool {
        let mut y = area.y;
        let mut i = 0;
        let pictures = blocks.iter().filter(|b| matches!(b, Block::Picture { .. })).count().max(1) as f64;
        let others: Vec<&Block> = blocks.iter().copied().filter(|b| !matches!(b, Block::Picture { .. })).collect();
        let for_pictures = ((area.h - self.height(&others, size, area.w)) / pictures).max(80.0);
        while i < blocks.len() {
            let words = |b: &&Block| matches!(b, Block::Paragraph(_) | Block::Quote(_) | Block::Heading(..) | Block::Item { .. });
            let run = blocks[i..].iter().take_while(|b| words(b)).count();
            if run > 0 {
                let part = &blocks[i..i + run];
                let high = self.height(part, size, area.w);
                let text: String = part.iter().map(|b| self.paragraph(b, size)).collect();
                let body = std::mem::take(&mut self.body);
                self.text(Area { y, h: high, ..area }, &text, body.then_some("body"), None);
                y += high;
                i += run;
                continue;
            }
            match blocks[i] {
                Block::Table(rows) => y += self.table(rows, Area { y, ..area }, size) + size,
                Block::Code { text, .. } => {
                    let small = size * 0.85;
                    let high = self.height(&blocks[i..=i], size, area.w) - size * 0.6;
                    let words = [Run { text: text.clone(), code: true, ..Default::default() }];
                    let line = self.line(&words, small, "1B232C", "", false);
                    self.text(Area { y, h: high, ..area }, &line, None, Some("F3F5F7"));
                    y += high + size * 0.6;
                }
                picture @ Block::Picture { .. } => {
                    self.picture(picture, Area { y, h: for_pictures - 10.0, ..area });
                    y += for_pictures;
                }
                _ => {}
            }
            i += 1;
        }
        y <= area.y + area.h + 1.0
    }

    fn paragraph(&mut self, block: &Block, size: f64) -> String {
        let after = |k: f64| format!(r#"<a:spcAft><a:spcPts val="{}"/></a:spcAft>"#, (size * k * 100.0) as i32);
        let accent = self.look.accent().to_owned();
        match block {
            Block::Heading(_, words) => {
                let color = tint(&accent, 0.0);
                self.line(words, size + 2.0, &color, &format!(r#"marL="0" indent="0">{}<a:buNone/>"#, after(0.4)), true)
            }
            Block::Quote(words) => {
                let words: Words = words.iter().map(|w| Run { italic: true, ..w.clone() }).collect();
                self.line(&words, size, "4A5562", &format!(r#"marL="{}" indent="0">{}<a:buNone/>"#, emu(16.0), after(0.5)), false)
            }
            Block::Item { depth, number, words, .. } => {
                let left = emu(20.0 * f64::from(depth + 1));
                let sign = match number {
                    Some(n) => {
                        format!(r#"<a:buFont typeface="+mj-lt"/><a:buAutoNum type="arabicPeriod" startAt="{}"/>"#, (*n).clamp(1, 32767))
                    }
                    None => format!(r#"<a:buFont typeface="Arial"/><a:buChar char="{}"/>"#, if *depth == 0 { "•" } else { "–" }),
                };
                let props = format!(
                    r#"marL="{left}" indent="-{}" lvl="{depth}">{}<a:buClr><a:srgbClr val="{accent}"/></a:buClr>{sign}"#,
                    emu(20.0),
                    after(0.35)
                );
                self.line(words, size, "2B3540", &props, false)
            }
            Block::Paragraph(words) => {
                self.line(words, size, "2B3540", &format!(r#"marL="0" indent="0">{}<a:buNone/>"#, after(0.5)), false)
            }
            _ => String::new(),
        }
    }

    fn picture(&mut self, block: &Block, area: Area) {
        let Block::Picture { path, alt } = block else { return };
        let picture = match source::picture(path, self.base) {
            Ok(p) => p,
            Err(why) => return self.left.push(why),
        };
        let name = format!("image{}.{}", self.pictures.len() + 1, picture.ext);
        let rel = self.link("image", &format!("../media/{name}"));
        let (w, h) = (f64::from(picture.width), f64::from(picture.height));
        let k = (area.w / w).min(area.h / h);
        let (w, h) = (w * k, h * k);
        let id = self.next();
        self.out.push_str(&format!(
            r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture {id}" descr="{}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId{rel}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
            escape(alt), emu(area.x + (area.w - w) / 2.0), emu(area.y + (area.h - h) / 2.0), emu(w), emu(h)
        ));
        self.pictures.push((name, picture.bytes));
    }

    /// Its height.
    fn table(&mut self, rows: &[Vec<Words>], area: Area, size: f64) -> f64 {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let widths = shares(rows, columns);
        let heights = self.row_heights(rows, size, area.w);
        let numbers = numbers(rows);
        let high: f64 = heights.iter().sum();
        let id = self.next();
        let grid: String = widths.iter().map(|w| format!(r#"<a:gridCol w="{}"/>"#, emu(w * area.w))).collect();
        let mut body = String::new();
        let none = |side: &str| format!(r#"<a:{side} w="0"><a:noFill/></a:{side}>"#);
        for (r, (row, h)) in rows.iter().zip(&heights).enumerate() {
            body.push_str(&format!(r#"<a:tr h="{}">"#, emu(*h)));
            for c in 0..columns {
                let words = row.get(c).cloned().unwrap_or_default();
                let side = if numbers.get(c) == Some(&true) { r#"algn="r" "# } else { "" };
                let text =
                    self.line(&words, (size - 3.0).max(11.0), "2B3540", &format!(r#"{side}marL="0" indent="0"><a:buNone/>"#), r == 0);
                let fill = if r == 0 {
                    format!(r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#, tint(self.look.accent(), 0.86))
                } else {
                    "<a:noFill/>".into()
                };
                body.push_str(&format!(
                    r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{text}</a:txBody><a:tcPr marL="{m}" marR="{m}" marT="{t}" marB="{t}" anchor="ctr">{}{}{}<a:lnB w="9525"><a:solidFill><a:srgbClr val="C8CDD3"/></a:solidFill></a:lnB>{fill}</a:tcPr></a:tc>"#,
                    none("lnL"), none("lnR"), none("lnT"), m = emu(8.0), t = emu(size * 0.2)
                ));
            }
            body.push_str("</a:tr>");
        }
        self.out.push_str(&format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Table {id}"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1"/><a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
            emu(area.x), emu(area.y), emu(area.w), emu(high)
        ));
        high
    }
}

/// The places of the title and the text, for the layout and the master.
fn holders() -> String {
    let one = |id: u8, name: &str, ph: &str, area: [f64; 4]| {
        let [x, y, w, h] = area.map(emu);
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {ph}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0"><a:normAutofit/></a:bodyPr><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{name}</a:t></a:r></a:p></p:txBody></p:sp>"#
        )
    };
    one(2, "Title", r#"type="title""#, [EDGE, 36.0, WIDE - 2.0 * EDGE, 62.0])
        + &one(3, "Text", r#"type="body" idx="1""#, [EDGE, TOP, WIDE - 2.0 * EDGE, BOTTOM - TOP])
}

fn master() -> String {
    let levels: String = (1..=5)
        .map(|i| {
            let left = emu(20.0 * f64::from(i));
            format!(
                r#"<a:lvl{i}pPr marL="{left}" indent="-{}"><a:spcAft><a:spcPts val="600"/></a:spcAft><a:buFont typeface="Arial"/><a:buChar char="•"/><a:defRPr sz="{}"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl{i}pPr>"#,
                emu(20.0),
                2000 - 100 * i
            )
        })
        .collect();
    format!(
        r#"{XML}<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{TREE}{}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="3000" b="1"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{levels}</p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>"#,
        holders()
    )
}

fn theme_xml(look: &Look) -> String {
    let (font, accent) = (escape(look.font()), look.accent());
    let color = |name: &str, hex: &str| format!(r#"<a:{name}><a:srgbClr val="{hex}"/></a:{name}>"#);
    let colors: String = [
        ("dk1", "1B232C"),
        ("lt1", "FFFFFF"),
        ("dk2", "3A4652"),
        ("lt2", "F3F5F7"),
        ("accent1", accent),
        ("accent2", "C7762B"),
        ("accent3", "4B8A5F"),
        ("accent4", "8A5A9E"),
        ("accent5", "B8504A"),
        ("accent6", "6B7785"),
        ("hlink", accent),
        ("folHlink", "6B7785"),
    ]
    .iter()
    .map(|(n, h)| color(n, h))
    .collect();
    let fonts = format!(r#"<a:latin typeface="{font}"/><a:ea typeface=""/><a:cs typeface=""/>"#);
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#.repeat(3);
    let line = |w: u32| format!(r#"<a:ln w="{w}"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#);
    format!(
        r#"{XML}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Pier"><a:themeElements><a:clrScheme name="Pier">{colors}</a:clrScheme><a:fontScheme name="Pier"><a:majorFont>{fonts}</a:majorFont><a:minorFont>{fonts}</a:minorFont></a:fontScheme><a:fmtScheme name="Pier"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
        line(9525),
        line(12700),
        line(19050),
        "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_other_programs_write_is_read() {
        // The look of a made deck, with a slide of another program in it.
        let files = [
            "_rels/.rels",
            "ppt/presentation.xml",
            "ppt/_rels/presentation.xml.rels",
            "ppt/slideMasters/slideMaster1.xml",
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            "ppt/slideLayouts/slideLayout1.xml",
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            "ppt/theme/theme1.xml",
        ];
        let zip = Zip::new(make(&Look::default(), &source::blocks("## One\n\nWords\n"), Path::new("."), &mut vec![]).unwrap()).unwrap();
        let mut files: Vec<(String, Vec<u8>)> = files.iter().map(|n| ((*n).to_owned(), zip.get(n).unwrap())).collect();
        let shape = |rot: &str, size: [u32; 2], fill: &str, body: &str| {
            format!(
                r#"<p:sp><p:spPr><a:xfrm {rot}><a:off x="1270000" y="1270000"/><a:ext cx="{}" cy="{}"/></a:xfrm>{fill}</p:spPr><p:txBody><a:bodyPr/><a:p>{body}</a:p></p:txBody></p:sp>"#,
                size[0] * 12700,
                size[1] * 12700
            )
        };
        let words = "<a:r><a:t>Side</a:t></a:r><m><t>x</t></m>";
        let cell =
            |of: &str, text: &str| format!("<a:tc {of}><a:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></a:txBody></a:tc>");
        let shapes = [
            shape(r#"rot="16200000""#, [200, 40], "", words),
            shape("", [50, 50], r#"<a:solidFill><a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr></a:solidFill>"#, ""),
            shape("", [50, 50], r#"<a:blipFill><a:blip r:embed="rId2"/></a:blipFill>"#, ""),
            shape("", [50, 50], "", r#"<a:fld type="slidenum"><a:t>1</a:t></a:fld>"#),
            format!(
                r#"<p:graphicFrame><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblGrid><a:gridCol w="12700"/><a:gridCol w="12700"/></a:tblGrid><a:tr h="9">{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
                cell(r#"gridSpan="2""#, "Both"),
                cell(r#"hMerge="1""#, "")
            ),
        ];
        files.push(("ppt/slides/slide1.xml".into(), format!(r#"<p:sld {NS}><p:cSld><p:spTree>{}</p:spTree></p:cSld><p:clrMapOvr><a:overrideClrMapping bg1="dk1" tx1="lt1"/></p:clrMapOvr></p:sld>"#, shapes.concat()).into_bytes()));
        files.push(("ppt/slides/_rels/slide1.xml.rels".into(), format!(r#"{RELS}<Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}/image" Target="../media/x.png"/></Relationships>"#).into_bytes()));
        let deck = read(&Zip::new(pack(&files)).unwrap()).unwrap();
        let slide = &deck.slides[0];
        assert_ne!(slide.background, Some([255; 3]), "its own dark colours");
        let What::Text(side) = &slide.items[0].what else { panic!() };
        assert_eq!((side.turn, slide.items[0].place), (3, [180.0, 20.0, 40.0, 200.0]));
        assert_eq!(slide.items[1].fill, Some(([0; 3], 0.5)));
        assert!(matches!(&slide.items[2].what, What::Picture(name, _) if name == "ppt/media/x.png"));
        let What::Table { rows, .. } = &slide.items.last().unwrap().what else { panic!() };
        assert_eq!((rows[0].1[0].span, rows[0].1[1].under), ([2, 1], true));
        assert_eq!(super::text(&deck), "##  (slide 1)\nSide[equation]\n[picture]\n|Both||\n|-|-|\n\n");
    }

    #[test]
    fn what_wraps_is_counted() {
        assert_eq!(lines(&[Run { text: "茶".repeat(320), ..Default::default() }], 22.0, 856.0), 9.0);
        // A part with a long text is an ordinary slide.
        let long = source::blocks(&format!("# Part\n\n{}\n", "many words ".repeat(90)));
        assert!(!pages(&long)[0].opens && pages(&source::blocks("# Part\n\nShort\n"))[0].opens);
        // Code too wide for the slide, over what follows it.
        let look = Look::default();
        let mut left = vec![];
        let maker = Maker {
            look: &look,
            base: Path::new("."),
            left: &mut left,
            out: String::new(),
            links: vec![],
            id: 2,
            pictures: vec![],
            body: true,
        };
        let high = |text: &str| maker.height(&[&Block::Code { text: text.into(), lang: String::new() }], 22.0, 856.0);
        assert!(high(&"x".repeat(200)) > high("x") * 1.6);
    }

    #[test]
    fn slides_made_are_read_back_in_their_places() {
        let dir = std::env::temp_dir().join(format!("pier-slides-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::new(40, 20).save(dir.join("p.png")).unwrap();
        let text = "# Tea & co\n\nA short talk\n\n## Why\n\n- **Warm** drink\n  - in winter\n- Cheap\n\n## Prices\n\n|Tea|Price|\n|-|-|\n|Green|3 €|\n\n## Two sides\n\n### For\n\nGood\n\n### Against\n\nHot\n\n## Look\n\nA picture\n\n![Box](p.png)\n";
        let mut left = vec![];
        let look = Look { accent: Some("AA3300".into()), ..Default::default() };
        let zip = Zip::new(make(&look, &source::blocks(text), &dir, &mut left).unwrap()).unwrap();
        assert!(left.is_empty(), "{left:?}");
        for name in [
            "[Content_Types].xml",
            "ppt/presentation.xml",
            "ppt/theme/theme1.xml",
            "ppt/slideMasters/slideMaster1.xml",
            "ppt/slideLayouts/slideLayout1.xml",
            "ppt/slides/slide1.xml",
            "ppt/slides/slide3.xml",
            "ppt/slides/_rels/slide5.xml.rels",
        ] {
            Document::parse(&zip.text(name).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let deck = read(&zip).unwrap();
        assert_eq!((deck.slides.len(), deck.width, deck.height), (5, 960.0, 540.0));
        assert_eq!(deck.slides[0].background, Some([0xAA, 0x33, 0]));
        assert_eq!(deck.slides[1].background, Some([255; 3]));
        let said = super::text(&deck);
        assert!(said.starts_with("## Tea & co (slide 1)\nA short talk\n\n## Why (2)\n- Warm drink\n  - in winter\n- Cheap\n"), "{said}");
        assert!(said.contains("|Tea|Price|\n|-|-|\n|Green|3 €|") && said.contains("[picture]"), "{said}");
        // The columns are side by side, the picture is in the slide and keeps its shape.
        let places: Vec<_> = deck.slides[3].items.iter().filter(|i| !i.title).map(|i| i.place).collect();
        assert!(places[0][0] + places[0][2] < places[1][0] && places[0][1] == places[1][1], "{places:?}");
        let picture = deck.slides[4].items.iter().find(|i| matches!(i.what, What::Picture(..))).unwrap().place;
        assert!((picture[2] / picture[3] - 2.0).abs() < 0.01 && picture[0] + picture[2] <= 960.0, "{picture:?}");
        assert_eq!(deck.pictures.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();

        let long = format!("## Long\n\n{}", "- a line of some words that goes on\n".repeat(60));
        make(&look, &source::blocks(&long), &dir, &mut left).unwrap();
        assert!(left[0].starts_with("slide 1 holds too much"), "{left:?}");
    }

    /// A slide as PowerPoint writes it, in a file of two; `shapes`: what is on it.
    fn file(shapes: &str) -> (Vec<u8>, String) {
        let zip =
            Zip::new(make(&Look::default(), &source::blocks("## One\n\nWords\n\n## Two\n"), Path::new("."), &mut vec![]).unwrap()).unwrap();
        let slide = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{}<p:sld {NS}><p:cSld><p:spTree>{TREE}{shapes}</p:spTree><p:extLst><p:ext uri="{{BB962C8B-B14F-4D97-AF65-F5344CB8AC3E}}"/></p:extLst></p:cSld><p:timing><p:tnLst/></p:timing></p:sld>"#,
            "\r\n"
        );
        (zip.with(&[("ppt/slides/slide1.xml", Some(slide.clone().into_bytes()))]), slide)
    }

    fn shape(ph: &str, paragraphs: &str) -> String {
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="4" name="x"/><p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="1270000"/><a:ext cx="2540000" cy="1270000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr><a:normAutofit fontScale="92500"/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"#
        )
    }

    fn words(deck: &mut Deck, item: usize) -> &mut Text {
        match &mut deck.slides[0].items[item].what {
            What::Text(text) => text,
            What::Table { rows, .. } => &mut rows[0].1[1].text,
            _ => panic!("no words"),
        }
    }

    /// `edit` on the one box of `paragraphs`: what they are in the saved file, all the rest being as it was.
    fn edited(paragraphs: &str, edit: impl FnOnce(&mut Text)) -> String {
        let (file, slide) = file(&shape(r#"<p:ph type="body" idx="9"/>"#, paragraphs));
        let mut deck = read(&Zip::new(file.clone()).unwrap()).unwrap();
        edit(words(&mut deck, 0));
        let string = words(&mut deck, 0).string();
        let saved = save(&deck, &file).unwrap();
        let (old, new) = (Zip::new(file).unwrap(), Zip::new(saved).unwrap());
        for name in ["ppt/slides/slide2.xml", "ppt/slides/_rels/slide1.xml.rels", "ppt/theme/theme1.xml", "[Content_Types].xml"] {
            assert!(old.get(name).is_some() && old.get(name) == new.get(name), "{name}");
        }
        let mut again = read(&new).unwrap();
        if !string.trim().is_empty() {
            assert_eq!(words(&mut again, 0).string(), string, "read back");
        }
        let (before, after) = slide.split_once(paragraphs).unwrap();
        let new = new.text("ppt/slides/slide1.xml").unwrap();
        new.strip_prefix(before).and_then(|n| n.strip_suffix(after)).expect("the rest as it was").to_owned()
    }

    const BOLD: &str = r#"<a:rPr lang="fr-FR" b="1" dirty="0"/>"#;
    const PLAIN: &str = r#"<a:rPr lang="fr-FR" dirty="0" err="1"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr>"#;
    const LINK: &str = r#"<a:rPr lang="fr-FR"><a:hlinkClick r:id="rId9"/></a:rPr>"#;

    #[test]
    fn what_is_typed_looks_as_the_letters_beside_it() {
        let run = |props: &str, text: &str| format!("<a:r>{props}<a:t>{text}</a:t></a:r>");
        let end = r#"<a:endParaRPr lang="fr-FR" dirty="0"/>"#;
        let props = r#"<a:pPr marL="342900" lvl="1"><a:buChar char="•"/></a:pPr>"#;
        let (bold, plain, link) = (run(BOLD, "Very"), run(PLAIN, " big "), run(LINK, "site"));
        let p = format!("<a:p>{props}{bold}{plain}{link}{end}</a:p>");
        // Nothing changed: nothing written.
        assert_eq!(edited(&p, |_| ()), p);
        // In a run, at the end of one, after a link (no more in it), with letters XML keeps for itself.
        let new = edited(&p, |t| {
            assert_eq!(t.string(), "Very big site");
            assert_eq!(t.insert(2, "é&<"), 3);
            assert_eq!(t.insert(7, "\u{1}!"), 1);
            t.insert(17, " \"x\" ");
        });
        let after = run(r#"<a:rPr lang="fr-FR"></a:rPr>"#, " &quot;x&quot; ")
            .replace(r#"<a:rPr lang="fr-FR"></a:rPr>"#, r#"<a:rPr lang="fr-FR"/>"#);
        assert_eq!(new, format!("<a:p>{props}{}{plain}{link}{after}{end}</a:p>", run(BOLD, "Veé&amp;&lt;ry!")));
        // A line and a break: the same points before, the look of the letters left.
        let new = edited(&p, |t| {
            assert_eq!(t.insert(4, "\r\nA\u{b}"), 3);
            assert_eq!((t.lines.len(), t.lines[1].sign.as_str()), (2, "•"));
        });
        let broken = format!("<a:br>{PLAIN}</a:br>");
        assert_eq!(new, format!("<a:p>{props}{bold}{end}</a:p><a:p>{props}{}{broken}{}{link}{end}</a:p>", run(PLAIN, "A"), plain));
        // All gone, then typed again: as the first letters were.
        let new = edited(&p, |t| {
            assert_eq!(t.delete(0..13), 0);
            t.insert(0, "New");
        });
        assert_eq!(new, format!("<a:p>{props}{}{end}</a:p>", run(BOLD, "New")));
        // Words in the place of others look as they did, a link too.
        let new = edited(&p, |t| {
            assert_eq!((t.delete(9..13), t.insert(9, "p"), t.insert(10, "age")), (9, 1, 3));
            assert_eq!((t.delete(0..4), t.insert(0, "So")), (0, 2));
        });
        assert_eq!(new, format!("<a:p>{props}{}{plain}{}{end}</a:p>", run(BOLD, "So"), run(LINK, "page")));
        // Across lines; one before which only whole lines go stays as it was.
        let two = format!("{p}<a:p>{plain}</a:p>\n<a:p>{link}{bold}</a:p>");
        assert_eq!(
            edited(&two, |t| assert_eq!(t.delete(10..14), 10)),
            format!("<a:p>{props}{bold}{plain}{}{plain}{end}</a:p>\n<a:p>{link}{bold}</a:p>", run(LINK, "s"))
        );
        assert_eq!(edited(&two, |t| assert_eq!(t.delete(0..20), 0)), format!("\n<a:p>{link}{bold}</a:p>"));
        // Everything: one line is left, it has to be.
        let end = r#"<a:endParaRPr lang="fr-FR" dirty="0" err="1"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:endParaRPr>"#;
        assert_eq!(edited(&format!("<a:p>{plain}</a:p><a:p/>"), |t| assert_eq!(t.delete(0..6), 0)), format!("<a:p>{end}</a:p>"));
        // An empty one.
        assert_eq!(
            edited(r#"<a:p><a:endParaRPr lang="en-US" sz="900"/></a:p><a:p/>"#, |t| {
                t.insert(0, "a");
                t.insert(2, "b\n");
            }),
            r#"<a:p><a:r><a:rPr lang="en-US" sz="900"/><a:t>a</a:t></a:r><a:endParaRPr lang="en-US" sz="900"/></a:p><a:p><a:r><a:t>b</a:t></a:r></a:p><a:p></a:p>"#
        );
    }

    #[test]
    fn bold_italic_and_underlined_are_set_on_the_letters_chosen() {
        let p = format!("<a:p><a:r>{BOLD}<a:t>One</a:t></a:r><a:r>{PLAIN}<a:t> two</a:t></a:r></a:p>");
        let new = edited(&p, |t| {
            t.restyle(1..7, 0); // not all bold: all are
            t.restyle(4..7, 2);
            t.restyle(0..1, 1);
            assert!(t.lines[0].letters.iter().all(|l| l.bold) && t.lines[0].letters.last().unwrap().underline);
        });
        assert!(new.contains(r#"<a:rPr lang="fr-FR" b="1" dirty="0" i="1"/><a:t>O</a:t>"#), "{new}");
        assert!(new.contains(r#"<a:rPr lang="fr-FR" dirty="0" b="1"/><a:t>ne</a:t>"#), "{new}");
        assert!(
            new.contains(r#"err="1" b="1" u="sng"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr><a:t>two</a:t>"#),
            "{new}"
        );
        assert!(edited(&p, |t| t.restyle(0..3, 0)).contains(r#"<a:rPr lang="fr-FR" dirty="0" b="0"/><a:t>One</a:t>"#));
        assert_eq!(without(r#" a = '"b="1"' b="2" bb="3""#, "b"), r#" a = '"b="1"' bb="3""#);
    }

    #[test]
    fn a_field_or_an_equation_stays_whole() {
        let field = r#"<a:fld id="{B6F15528}" type="datetime1"><a:rPr lang="fr-FR"/><a:pPr/><a:t>27/12</a:t></a:fld>"#;
        let maths = r#"<m:m xmlns:m="urn:m"><m:t>x</m:t></m:m>"#;
        let other = r#"<a:new><a:rPr/><!-- later --></a:new>"#;
        let p = format!("<a:p>{field}<a:r><a:t> on </a:t></a:r>{maths}{other}<a:br/></a:p>");
        let run = |text: &str| format!("<a:r><a:t>{text}</a:t></a:r>");
        let new = edited(&p, |t| {
            assert_eq!(t.string(), "27/12 on [equation]\u{b}");
            // In the middle of the field, then of the equation: after them.
            assert_eq!(t.insert(12, "!"), 8);
            assert_eq!(t.insert(2, "?"), 4);
        });
        let typed = format!("<a:r><a:rPr lang=\"fr-FR\"/><a:t>?</a:t></a:r>{}{maths}{}{other}<a:br/>", run(" on "), run("!"));
        assert!(new == format!("<a:p>{field}{typed}</a:p>") || new.contains(&format!("{maths}{other}{}", run("!"))), "{new}");
        // A letter taken out of one: all of it.
        assert_eq!(edited(&p, |t| assert_eq!(t.delete(4..5), 0)), format!("<a:p>{}{maths}{other}<a:br/></a:p>", run(" on ")));
        assert_eq!(edited(&p, |t| assert_eq!(t.delete(8..10), 8)), format!("<a:p>{field}{}{other}<a:br/></a:p>", run(" on")));
    }

    #[test]
    fn what_can_be_changed_and_what_cannot() {
        let cell = |of: &str, text: &str| {
            format!(
                r#"<a:tc{of}><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{text}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"#
            )
        };
        let table = format!(
            r#"<p:graphicFrame><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w="12700"/><a:gridCol w="12700"/></a:tblGrid><a:tr h="9">{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
            cell("", "A"),
            cell("", "B")
        );
        let said = |text: &str| shape("", &format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"));
        let both = |old: &str| {
            format!(
                r#"<mc:AlternateContent xmlns:mc="urn:mc"><mc:Choice Requires="a14">{}</mc:Choice><mc:Fallback>{old}</mc:Fallback></mc:AlternateContent>"#,
                said("New")
            )
        };
        let group = |inner: &str| format!("<p:grpSp><p:nvGrpSpPr/><p:grpSpPr/>{inner}</p:grpSp>");
        let title = shape(r#"<p:ph type="title"/>"#, "<a:p><a:endParaRPr/></a:p>");
        // The other way to name the same things.
        let own = said("Own").replace("<a:", "<d:").replace("</a:", "</d:").replacen(
            "<p:sp>",
            &format!(r#"<p:sp xmlns:d="{}">"#, "http://schemas.openxmlformats.org/drawingml/2006/main"),
            1,
        );
        let (file, slide) = file(&[title, table, both(&said("Old")), both(""), group(&said("In")), shape("", "<a:p/>"), own].concat());
        let mut deck = read(&Zip::new(file.clone()).unwrap()).unwrap();
        // The box without words is not drawn; the title waits for some.
        assert_eq!(deck.slides[0].items.len(), 6);
        assert_eq!((words(&mut deck, 0).hint, words(&mut deck, 0).is_empty()), ("Click to add title", true));
        let can: Vec<bool> = (0..6).map(|i| words(&mut deck, i).is_editable()).collect();
        assert_eq!(can, [true, true, false, true, true, true]);
        for (i, text) in [(5, "f"), (0, "a"), (1, "b"), (3, "d"), (4, "e")] {
            words(&mut deck, i).insert(0, text);
        }
        let What::Text(second) = &mut deck.slides[1].items[0].what else { panic!() };
        second.insert(3, "!");
        let saved = Zip::new(save(&deck, &file).unwrap()).unwrap();
        let mut expected = slide;
        for (old, new) in [
            ("<a:p><a:endParaRPr/></a:p>", "<a:p><a:r><a:t>a</a:t></a:r><a:endParaRPr/></a:p>"),
            ("<a:t>B<", "<a:t>bB<"),
            (
                "<a:t>New</a:t></a:r></a:p></p:txBody></p:sp></mc:Choice><mc:Fallback></",
                "<a:t>dNew</a:t></a:r></a:p></p:txBody></p:sp></mc:Choice><mc:Fallback></",
            ),
            ("<a:t>In<", "<a:t>eIn<"),
            ("<d:t>Own<", "<d:t>fOwn<"),
        ] {
            assert_eq!(expected.matches(old).count(), 1, "{old}");
            expected = expected.replace(old, new);
        }
        assert_eq!(saved.text("ppt/slides/slide1.xml").unwrap(), expected);
        assert!(super::text(&read(&saved).unwrap()).contains("## Two! (2)"));
        // The layout's own words are not the slide's.
        assert!(deck.slides.iter().flat_map(|s| &s.items).count() > 6);
    }

    #[test]
    fn numbers_follow_the_lines() {
        let item = |text: &str| format!(r#"<a:p><a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr><a:r><a:t>{text}</a:t></a:r></a:p>"#);
        edited(&[item("a"), item("b")].concat(), |t| {
            let signs = |t: &Text| t.lines.iter().map(|l| l.sign.clone()).collect::<Vec<_>>();
            t.insert(1, "\n");
            assert_eq!(signs(t), ["1.", "", "1."]);
            t.insert(2, "x");
            assert_eq!(signs(t), ["1.", "2.", "3."]);
            t.delete(1..3);
            assert_eq!(signs(t), ["1.", "2."]);
        });
        // A number no list has.
        let far = item("a").replace("Period", &format!(r#"Period" startAt="{}"#, usize::MAX));
        edited(&far.repeat(2), |t| assert_eq!((t.lines[0].sign.as_str(), t.lines[1].sign.as_str()), ("32767.", "32768.")));
    }

    #[test]
    fn a_head_cell_is_white_on_dark_and_held_where_it_says() {
        let solid = |c: &str| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
        let cell = |look: &str, anchor: &str, fill: &str| {
            format!(
                "<a:tc><a:txBody><a:p><a:r><a:rPr>{look}</a:rPr><a:t>x</a:t></a:r></a:p></a:txBody><a:tcPr{anchor}>{fill}</a:tcPr></a:tc>"
            )
        };
        let cells = [
            cell("", "", ""),
            cell("", r#" anchor="b""#, &solid("102030")),
            cell("", r#" anchor="ctr""#, &solid("F0F0F0")),
            cell(&solid("AA0000"), r#" anchor="t""#, &solid("102030")),
        ];
        let table = format!(
            r#"<p:graphicFrame><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr firstRow="1"><a:tableStyleId>x</a:tableStyleId></a:tblPr><a:tblGrid/><a:tr h="9">{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
            cells.concat()
        );
        let deck = read(&Zip::new(file(&table).0).unwrap()).unwrap();
        let What::Table { rows, .. } = &deck.slides[0].items[0].what else { panic!() };
        let looks: Vec<_> = rows[0].1.iter().map(|c| (c.text.lines[0].letters[0].color, c.text.anchor)).collect();
        assert_eq!((looks[0], looks[1], looks[3]), (([255; 3], 0.0), ([255; 3], 1.0), ([170, 0, 0], 0.0)));
        assert!(is_dark(looks[2].0) && looks[2].1 == 0.5);
    }

    #[test]
    fn a_slide_listed_twice_is_there_once() {
        let zip = Zip::new(file("").0).unwrap();
        let main = zip.text("ppt/presentation.xml").unwrap();
        let (from, to) = (main.find("<p:sldId ").unwrap(), main.find("</p:sldIdLst>").unwrap());
        let main = main.replace(&main[from..to], &main[from..to].repeat(2));
        let file = zip.with(&[("ppt/presentation.xml", Some(main.into_bytes()))]);
        assert_eq!(read(&Zip::new(file).unwrap()).unwrap().slides.len(), 2);
    }

    /// Edits at random: what is saved is always read back the same, and what was never touched stays.
    #[test]
    fn any_edit_is_read_back_the_same() {
        let run = |props: &str, text: &str| format!("<a:r>{props}<a:t>{text}</a:t></a:r>");
        let field = r#"<a:fld id="{1}" type="slidenum"><a:t>12</a:t></a:fld>"#;
        let p = [
            format!("<a:p>{}<a:br/>{field}{}</a:p>", run(BOLD, "One é"), run(LINK, "link")),
            "<a:p/>".into(),
            format!("<a:p>{}{field}<a:endParaRPr/></a:p>", run("", "tab\tbed")),
            format!(r#"<a:p><a:pPr algn="ctr"/>{}</a:p>"#, run(PLAIN, "last")),
        ];
        let mut seed = 7u64;
        let mut next = move |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        for _ in 0..200 {
            edited(&p.concat(), |t| {
                for _ in 0..next(12) {
                    let before = t.string().chars().count();
                    let (a, b) = (next(before + 1), next(before + 1));
                    let (a, b) = (a.min(b), a.max(b));
                    match next(4) {
                        0 => {
                            let to = t.delete(a..b);
                            assert!(to <= a && t.string().chars().count() <= before - (b - a));
                        }
                        1 => t.restyle(a..b, next(3)),
                        _ => {
                            let words = ["x", " y\n", "\u{b}", "a\r\nb\rc", "", "<&>\""][next(6)];
                            let clean = words.replace("\r\n", "\n").replace('\r', "\n");
                            let (to, count) = (a + t.insert(a, words), clean.chars().count());
                            let now: Vec<char> = t.string().chars().collect();
                            assert_eq!((now.len(), now[to - count..to].iter().collect::<String>()), (before + count, clean));
                        }
                    }
                }
            });
        }
    }
}
