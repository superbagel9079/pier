//! Pi's answers as Markdown, in Pier's own style: inline code in the link colour, blocks of code on a card, links as colored text (not
//! clickable: a model's answer cannot send anyone to a web page with one click). Parsing is pure and tested; drawing
//! only lays the pieces out.

use eframe::egui::{self, Color32, FontId, RichText, TextFormat, text::LayoutJob};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Parser, Tag, TagEnd};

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
}

/// Splits Markdown into blocks. Works on partial text too (a streamed answer): what is open is closed at the end.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut spans: Vec<Span> = Vec::new();
    let (mut strong, mut em, mut link, mut quote) = (0, 0, 0, 0);
    let mut heading: Option<u8> = None;
    let mut code: Option<String> = None;
    let mut language = String::new();
    // One entry per open list: the next number of an ordered list, None for bullets.
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut item: Option<(usize, String)> = None;

    let add = |spans: &mut Vec<Span>, text: &str, code_span: bool, strong: usize, em: usize, link: usize| {
        let style = Span { text: String::new(), strong: strong > 0, em: em > 0, code: code_span, link: link > 0 };
        match spans.last_mut() {
            Some(last) if Span { text: String::new(), ..last.clone() } == style => last.text.push_str(text),
            _ => spans.push(Span { text: text.to_owned(), ..style }),
        }
    };

    for event in Parser::new(text) {
        match event {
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
                // A nested list: its parent item's text comes first.
                if let Some((depth, marker)) = item.take() {
                    out.push(Block::Item(depth, marker, trimmed(std::mem::take(&mut spans))));
                }
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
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
                if let Some((depth, marker)) = item.take() {
                    out.push(Block::Item(depth, marker, trimmed(std::mem::take(&mut spans))));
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
    if let Some(c) = code {
        out.push(Block::Code(language, c.trim_end_matches('\n').to_owned()));
    } else if let Some((depth, marker)) = item {
        out.push(Block::Item(depth, marker, trimmed(spans)));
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

/// Text with its styles, laid out to wrap at the available width.
fn job(ui: &egui::Ui, spans: &[Span], size: f32, base: Color32) -> LayoutJob {
    let v = ui.visuals();
    let mut job = LayoutJob::default();
    for s in spans {
        let font = if s.code {
            // pier-interface's file names and code words: the text's own font, a size smaller.
            FontId::proportional(size * 0.86)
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
        // Inline code as pier-interface shows it: the link colour on its own faint tint.
        let background = if s.code { v.hyperlink_color.gamma_multiply(0.10) } else { Color32::TRANSPARENT };
        // Spaces inside the tint, so it does not touch the letters.
        let text = if s.code { format!("\u{2009}{}\u{2009}", s.text) } else { s.text.clone() };
        job.append(&text, 0.0, TextFormat { font_id: font, color, italics: s.em, background, ..Default::default() });
    }
    job.wrap.max_width = ui.available_width();
    job
}

pub fn show(ui: &mut egui::Ui, text: &str) {
    let body = ui.text_style_height(&egui::TextStyle::Body);
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let color = ui.visuals().text_color();
    for (i, block) in blocks(text).iter().enumerate() {
        if i > 0 {
            ui.add_space(body * 0.35);
        }
        match block {
            Block::Heading(level, spans) => {
                let scale = [1.35, 1.2, 1.08, 1.0][usize::from(*level).clamp(1, 4) - 1];
                let spans: Vec<Span> = spans.iter().map(|s| Span { strong: true, ..s.clone() }).collect();
                let job = job(ui, &spans, size * scale, ui.visuals().strong_text_color());
                ui.label(job);
            }
            Block::Paragraph(spans) => {
                ui.label(job(ui, spans, size, color));
            }
            Block::Quote(spans) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(12.0);
                    let job = job(ui, spans, size, ui.visuals().weak_text_color());
                    ui.label(job);
                });
            }
            Block::Item(depth, marker, spans) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(14.0 * *depth as f32 - 6.0);
                    ui.label(RichText::new(marker).color(ui.visuals().weak_text_color()));
                    let job = job(ui, spans, size, color);
                    ui.label(job);
                });
            }
            Block::Code(language, code) => code_block(ui, language, code),
            Block::Rule => {
                ui.separator();
            }
        }
    }
}

/// A block of code on a card: its language and a Copy button on a bar above it, its text coloured by kind of word for
/// the languages egui knows (Rust, Python, JavaScript and TypeScript, shell, JSON, TOML, YAML, SQL, C and C++).
fn code_block(ui: &mut egui::Ui, language: &str, code: &str) {
    use egui_extras::syntax_highlighting::{CodeTheme, highlight};
    let t = super::style::theme(ui);
    let radius = super::style::radius(ui);
    let frame = egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(radius);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        // The bar: the language, and Copy (Copied for a moment once clicked).
        let top = egui::CornerRadius { nw: radius, ne: radius, sw: 0, se: 0 };
        let bar = egui::Frame::new().fill(t.fg.gamma_multiply(0.04)).corner_radius(top).inner_margin(egui::Margin {
            left: 12,
            right: 4,
            top: 2,
            bottom: 2,
        });
        bar.show(ui, |ui| {
            ui.horizontal(|ui| {
                let name = if language.is_empty() { "text" } else { language };
                ui.label(RichText::new(name).small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let id = egui::Id::NULL.with(("copied", code));
                    let now = ui.input(|i| i.time);
                    let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 1.5);
                    let (icon, hint) = if copied { (super::icons::CHECK, "Copied") } else { (super::icons::COPY, "Copy") };
                    if super::style::icon_button(ui, icon, hint, false).clicked() {
                        ui.ctx().copy_text(code.to_owned());
                        ui.data_mut(|d| d.insert_temp(id, now));
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
                    }
                });
            });
        });
        let separator = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), separator, egui::Stroke::new(1.0, t.line));
        egui::Frame::new().inner_margin(12.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let theme = CodeTheme::from_style(ui.style());
            let mut job = highlight(ui.ctx(), ui.style(), &theme, code, language);
            job.wrap.max_width = ui.available_width();
            ui.add(egui::Label::new(job).selectable(true));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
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
