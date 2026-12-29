//! A PowerPoint file shown slide under slide, its words edited in place.

use super::document_view::{Picture, color, paged};
use super::style;
use eframe::egui::text::{CCursor, CCursorRange, CharIndex, LayoutJob, TextWrapping};
use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, TextBuffer, pos2, vec2};
use pier::document;
use pier::document::slides::{self, Deck, Item, Line, Shape, Text, What};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// A text: its slide, its item there, and its row and column in a table.
type Spot = (usize, usize, Option<(usize, usize)>);

/// What was done, to go back to and forth.
struct Past<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    /// How many were done when it was as the file is.
    saved: Option<usize>,
}

impl<T> Past<T> {
    fn new(clean: bool) -> Self {
        Self { undo: vec![], redo: vec![], saved: clean.then_some(0) }
    }

    fn clean(&self) -> bool {
        self.saved == Some(self.undo.len())
    }

    fn done(&mut self, before: T) {
        self.saved = self.saved.filter(|s| *s <= self.undo.len());
        self.redo.clear();
        self.undo.push(before);
    }

    /// One step back or forth, if there is one: `swap` puts it in place, and what was there in it.
    fn step(&mut self, back: bool, swap: impl FnOnce(&mut T)) -> bool {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(mut step) = from.pop() else { return false };
        swap(&mut step);
        to.push(step);
        true
    }
}

/// The text being typed in.
struct Edit {
    at: Spot,
    before: Vec<Line>,
    past: Past<(Vec<Line>, CCursorRange)>,
    /// When it last changed, and by a letter more (1), a letter less (-1) or something else: letters in a row are one step.
    last: (f64, isize),
    /// Where it was clicked: the cursor goes there.
    click: Option<egui::Pos2>,
    /// Its slide is out of sight: it takes the keyboard again when it is back.
    away: bool,
}

/// What Ctrl+F looks for in the slides.
#[derive(Default)]
struct Found {
    words: String,
    /// The slides as they were then (`View::mark`).
    mark: Mark,
    /// Each time they are written: the text, and their letters in it. In order.
    hits: Vec<(Spot, Range<usize>)>,
    current: usize,
    /// The current one is to be brought in sight.
    jump: bool,
}

/// How many steps can be undone and done again, in the file then in the text being typed in, and when that one changed.
type Mark = ([usize; 4], f64);

/// An open PowerPoint file.
pub struct View {
    deck: Deck,
    pictures: HashMap<String, Picture>,
    edit: Option<Box<Edit>>,
    past: Past<(Spot, Vec<Line>)>,
    /// A slide to bring in sight: it changed, or the search goes to it.
    go: Option<usize>,
    found: Found,
}

impl View {
    pub fn new(deck: Deck) -> Self {
        let pictures = deck.pictures.iter().filter_map(|(name, bytes)| Some((name.clone(), Picture::new(bytes.clone())?))).collect();
        Self { deck, pictures, edit: None, past: Past::new(true), go: None, found: Found::default() }
    }

    /// Read again from the disk: at the same place as `old`.
    pub fn after(self, _old: Self) -> Self {
        self
    }

    /// Another one after each change.
    fn mark(&self) -> Mark {
        let edit = self.edit.as_ref();
        let [undo, redo] = edit.map_or([0; 2], |e| [e.past.undo.len(), e.past.redo.len()]);
        ([self.past.undo.len(), self.past.redo.len(), undo, redo], edit.map_or(0.0, |e| e.last.0))
    }

    /// Looks for `words` in the slides, again only when one of them changed; how many times they are there.
    fn look(&mut self, words: &str) -> usize {
        let mark = self.mark();
        if self.found.words != words || self.found.mark != mark {
            let mut hits = vec![];
            let mut add = |at: Spot, text: &Text| {
                hits.extend(super::search::hits_in_lines(&text.string(), words).into_iter().map(|letters| (at, letters)));
            };
            for (i, slide) in self.deck.slides.iter().enumerate() {
                for (n, item) in slide.items.iter().enumerate() {
                    match &item.what {
                        What::Text(text) => add((i, n, None), text),
                        What::Table { widths, rows } => {
                            for (r, (_, cells)) in rows.iter().enumerate() {
                                let shown = cells.iter().enumerate().take(widths.len()).filter(|(_, cell)| !cell.under);
                                shown.for_each(|(c, cell)| add((i, n, Some((r, c))), &cell.text));
                            }
                        }
                        _ => {}
                    }
                }
            }
            self.found = Found { words: words.to_owned(), mark, hits, ..Default::default() };
        }
        self.found.hits.len()
    }

    /// Ctrl+F: Pier's search bar over the slides. `id`: the editor's, `search`: the search's.
    fn search(&mut self, ui: &mut egui::Ui, id: egui::Id, search: u64) {
        use super::search as bar;
        let ctx = ui.ctx().clone();
        let mut find = bar::get(&ctx, search);
        // The search first: egui has just taken the keyboard from the text, which has it back.
        let is_typed = self.edit.is_some() && ui.memory(|m| m.focused().is_none_or(|f| f == id));
        if find.open && is_typed && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            find.open = false;
            bar::set(&ctx, search, find);
            ui.memory_mut(|m| m.request_focus(id));
        }
        let room = ui.available_rect_before_wrap();
        let find = bar::bar(ui, search, "Find in the file", false, room, |words| self.look(words));
        if !find.open {
            self.found = Found::default();
            return;
        }
        self.found.current = find.current.min(self.found.hits.len().saturating_sub(1));
        if find.jump {
            bar::jumped(&ctx, search);
            self.go = self.found.hits.get(self.found.current).map(|hit| hit.0.0);
            self.found.jump = true;
        }
    }

    /// Whether it holds edits that are not in the file.
    pub fn dirty(&self) -> bool {
        !self.edit.as_ref().map_or(self.past.clean(), |e| e.past.clean())
    }

    /// The whole file with the edits in it; `bytes`: the file as it was read.
    pub fn save(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let deck = &self.deck;
        document::roomy(|| slides::save(deck, bytes))
    }

    /// What `save` gave is on the disk, and is now what the file was read from.
    pub fn saved(&mut self) {
        match &mut self.edit {
            Some(edit) => {
                edit.past.saved = Some(edit.past.undo.len());
                edit.last.1 = 0;
                self.past.saved = None;
            }
            None => self.past.saved = Some(self.past.undo.len()),
        }
    }

    /// The keyboard left the text: all that was typed there is one step.
    fn end(&mut self) {
        let Some(edit) = self.edit.take() else { return };
        let (steps, before) = (edit.past.undo.len(), self.past.undo.len());
        if edit.past.saved == Some(0) {
            self.past.saved = Some(before);
        }
        if steps > 0 {
            self.past.done((edit.at, edit.before));
            if edit.past.saved == Some(steps) {
                self.past.saved = Some(before + 1);
            }
        }
    }

    /// A step back or forth in the text being typed in, else in all that was done before; `id`: the editor's.
    fn undo(&mut self, ctx: &egui::Context, id: egui::Id, back: bool) {
        if let Some(edit) = &mut self.edit {
            let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
            let mut cursor = state.cursor.char_range().unwrap_or_default();
            let text = text_at(&mut self.deck, edit.at);
            let stepped = edit.past.step(back, |(lines, at)| {
                if let Some(text) = text {
                    text.swap(lines);
                }
                std::mem::swap(&mut cursor, at);
            });
            if stepped {
                edit.last.1 = 0;
                state.cursor.set_char_range(Some(cursor));
                state.store(ctx, id);
                self.go = edit.away.then_some(edit.at.0);
                return;
            }
            // What was typed here since comes after all that could be done again.
            let more = if back { !self.past.undo.is_empty() } else { edit.past.undo.is_empty() && !self.past.redo.is_empty() };
            if !more {
                return;
            }
            self.end();
        }
        self.past.step(back, |(at, lines)| {
            if let Some(text) = text_at(&mut self.deck, *at) {
                text.swap(lines);
            }
            self.go = Some(at.0);
        });
    }

    /// The slide in sight, and how many there are. `search`: the id of the file's search.
    pub fn show(&mut self, ui: &mut egui::Ui, zoom: &mut f32, path: &Path, search: u64) -> (usize, usize) {
        // The id the page's Ctrl+S knows its editor by.
        let id = egui::Id::NULL.with(("file_editor", path));
        self.search(ui, id, search);
        let focus = ui.memory(|m| m.focused());
        // Taken while typing with nothing to undo too: egui's editor has its own past, without the looks.
        if (focus == Some(id) || (focus.is_none() && !style::covered(ui.ctx())))
            && (self.edit.is_some() || !(self.past.undo.is_empty() && self.past.redo.is_empty()))
            && let Some(back) = asked(ui)
        {
            self.undo(ui.ctx(), id, back);
        }
        let Self { deck, pictures, edit, go, found, .. } = self;
        let sizes: Vec<(f32, f32)> = deck.slides.iter().map(|_| (deck.width, deck.height)).collect();
        let (mut clicked, mut drawn) = (None, false);
        let at = paged(ui, &sizes, zoom, path, |ui, i, rect| {
            if let Some(to) = go.take()
                && to != i
            {
                // `paged` leaves 14 points between two.
                let by = (to as f32 - i as f32) * (rect.height() + 14.0);
                ui.scroll_to_rect(rect.translate(vec2(0.0, by)), None);
            }
            drawn |= edit.as_ref().is_some_and(|e| e.at.0 == i);
            clicked = slide(ui, deck, (i, rect), pictures, edit, found, id).or(clicked);
        });
        Picture::let_go(pictures.values_mut());
        if let Some(edit) = &mut self.edit {
            edit.away = !drawn;
            let focus = ui.memory(|m| m.focused());
            // Out of sight it has no keyboard to lose: a click ends it, as it does in sight.
            let left = if drawn { focus != Some(id) } else { focus.is_some_and(|f| f != id) || ui.input(|i| i.pointer.any_click()) };
            if left {
                self.end();
            }
        }
        if let Some((at, place)) = clicked
            && let Some(text) = text_at(&mut self.deck, at)
        {
            let before = text.lines.clone();
            self.end();
            let past = Past::new(self.past.clean());
            self.edit = Some(Box::new(Edit { at, before, past, last: (0.0, 0), click: Some(place), away: false }));
            ui.ctx().request_repaint();
        }
        at
    }
}

fn text_at(deck: &mut Deck, (slide, item, cell): Spot) -> Option<&mut Text> {
    match (&mut deck.slides.get_mut(slide)?.items.get_mut(item)?.what, cell) {
        (What::Text(text), None) => Some(text),
        (What::Table { rows, .. }, Some((r, c))) => Some(&mut rows.get_mut(r)?.1.get_mut(c)?.text),
        _ => None,
    }
}

/// Ctrl+Z (true), or Ctrl+Y and Ctrl+Shift+Z.
fn asked(ui: &egui::Ui) -> Option<bool> {
    ui.input_mut(|i| {
        if i.modifiers.alt {
            None // AltGr, on its way to a letter
        } else if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y) {
            Some(false)
        } else {
            i.consume_key(Modifiers::COMMAND, Key::Z).then_some(true)
        }
    })
}

/// The text a click goes to.
struct Under {
    at: Spot,
    rect: egui::Rect,
    /// The pointer is on its words, not on an empty part.
    words: bool,
}

/// The slide being drawn.
struct Page<'a> {
    /// Around the text under the pointer, or typed in.
    accent: Color32,
    painter: egui::Painter,
    rect: egui::Rect,
    /// Its points to the screen's.
    k: f32,
    pictures: &'a mut HashMap<String, Picture>,
    edit: Option<&'a mut Edit>,
    found: &'a mut Found,
    /// The editor's.
    id: egui::Id,
    /// The pointer, and the text under it.
    pointer: Option<egui::Pos2>,
    under: Option<Under>,
}

/// Draws a slide; the text clicked in it, and where.
fn slide(
    ui: &mut egui::Ui,
    deck: &mut Deck,
    (i, rect): (usize, egui::Rect),
    pictures: &mut HashMap<String, Picture>,
    edit: &mut Option<Box<Edit>>,
    found: &mut Found,
    id: egui::Id,
) -> Option<(Spot, egui::Pos2)> {
    let k = rect.width() / deck.width;
    let slide = &mut deck.slides[i];
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let paper = slide.background.unwrap_or([255; 3]);
    painter.rect_filled(rect, 0, color(paper));
    let ground = ui.interact(rect, id.with(i), egui::Sense::CLICK);
    let edit = edit.as_deref_mut().filter(|e| e.at.0 == i);
    // Pier's accent is nearly white in a dark theme: on white paper it would not show.
    let away = if document::is_dark(paper) { Color32::WHITE } else { Color32::BLACK };
    let accent = style::readable_on(style::theme(ui).accent, away, &[color(paper)]);
    let mut page = Page { accent, painter, rect, k, pictures, edit, found, id, pointer: ground.hover_pos(), under: None };
    for (n, item) in slide.items.iter_mut().enumerate() {
        page.item(ui, (i, n), item);
    }
    let Under { at, rect, .. } = page.under?;
    page.painter.rect_stroke(rect, 0, egui::Stroke::new(1.0, accent), egui::StrokeKind::Outside);
    ui.set_cursor_icon(egui::CursorIcon::Text);
    ground.clicked().then_some((at, page.pointer?))
}

impl Page<'_> {
    fn item(&mut self, ui: &mut egui::Ui, (i, n): (usize, usize), item: &mut Item) {
        let (painter, page, k) = (self.painter.clone(), self.rect, self.k);
        let [x, y, w, h] = item.place;
        let rect = if w.is_finite() { egui::Rect::from_min_size(page.min + vec2(x, y) * k, vec2(w, h) * k) } else { page };
        let fill = item.fill.map_or(Color32::TRANSPARENT, |(c, a)| color(c).gamma_multiply(a));
        let line = item.line.map_or(egui::Stroke::NONE, |(c, w)| egui::Stroke::new((w * k).max(0.5), color(c)));
        // What it hides is not to be clicked.
        let hides = item.fill.is_some() || matches!(item.what, What::Picture(..) | What::Table { .. } | What::Other(_));
        if hides && self.pointer.is_some_and(|p| rect.contains(p)) {
            self.under = None;
        }
        match item.shape {
            Shape::Ellipse => {
                painter.add(egui::epaint::EllipseShape {
                    center: rect.center(),
                    radius: rect.size() / 2.0,
                    fill,
                    stroke: line,
                    angle: 0.0,
                });
            }
            Shape::Line(false) => drop(painter.line_segment([rect.left_top(), rect.right_bottom()], line)),
            Shape::Line(true) => drop(painter.line_segment([rect.left_bottom(), rect.right_top()], line)),
            shape => {
                let round = if shape == Shape::Round { (rect.width().min(rect.height()) * 0.16).min(40.0) } else { 0.0 };
                painter.rect(rect, round, fill, line, egui::StrokeKind::Middle);
            }
        }
        match &mut item.what {
            What::Nothing => {}
            What::Text(text) => self.text(ui, (i, n, None), text, rect),
            What::Picture(name, [l, t, r, b]) => {
                if let Some(texture) = self.pictures.get_mut(name).and_then(|p| p.texture(painter.ctx())) {
                    painter.image(texture, rect, egui::Rect::from_min_max(pos2(*l, *t), pos2(*r, *b)), Color32::WHITE);
                }
            }
            What::Table { widths, rows } => {
                let line = egui::Stroke::new((0.75 * k).max(0.5), Color32::from_gray(200));
                let wide = |i: usize, span: usize| widths.iter().skip(i).take(span).sum::<f32>();
                // As high as its longest cell needs; one over several rows has the room of them all.
                let need = |(i, c): (usize, &slides::TableCell)| {
                    let m = c.text.margin;
                    laid(&painter, &c.text, (wide(i, c.span[0]) - m[0] - m[2]) * k, k, 1.0).high + (m[1] + m[3]) * k
                };
                let row = |(h, cells): &(f32, Vec<slides::TableCell>)| {
                    cells.iter().enumerate().take(widths.len()).filter(|(_, c)| !c.under && c.span[1] == 1).map(need).fold(h * k, f32::max)
                };
                let heights: Vec<f32> = rows.iter().map(row).collect();
                let mut y = rect.top();
                for (r, ((_, cells), high)) in rows.iter_mut().zip(&heights).enumerate() {
                    let mut x = rect.left();
                    for (c, (cell, w)) in cells.iter_mut().zip(widths.iter()).enumerate() {
                        let tall: f32 = heights.iter().skip(r).take(cell.span[1]).sum();
                        let at = egui::Rect::from_min_size(pos2(x, y), vec2(wide(c, cell.span[0]) * k, tall));
                        x += w * k;
                        if cell.under {
                            continue;
                        }
                        if let Some(fill) = cell.fill {
                            painter.rect_filled(at, 0, color(fill));
                        }
                        self.text(ui, (i, n, Some((r, c))), &mut cell.text, at);
                        painter.hline(at.x_range(), at.bottom(), line);
                    }
                    y += high;
                }
            }
            What::Other(name) => {
                painter.rect(rect, 0, Color32::from_gray(242), egui::Stroke::new(1.0, Color32::from_gray(205)), egui::StrokeKind::Inside);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional((14.0 * k).max(8.0)),
                    Color32::from_gray(110),
                );
            }
        }
    }

    /// Tints the words the search found in a text, and goes to the current ones when it asks so.
    fn tint(&mut self, ui: &egui::Ui, spot: Spot, text: &Text, rect: egui::Rect) {
        let hits = &self.found.hits;
        let first = hits.partition_point(|hit| hit.0 < spot);
        let here = hits[first..].iter().take_while(|hit| hit.0 == spot).count();
        if here == 0 {
            return;
        }
        let laid = placed(&self.painter, text, rect, self.k);
        // Which one, and where.
        let mut tinted: Vec<(usize, egui::Rect)> = vec![];
        let mut start = 0;
        for (at, galley, _) in &laid.lines {
            for row in &galley.rows {
                let end = start + row.char_count_excluding_newline().0;
                let band = row.rect().translate(at.to_vec2());
                let x = |letter: usize| band.left() + row.x_offset(letter.saturating_sub(start).into());
                for (i, (_, hit)) in hits.iter().enumerate().skip(first).take(here).filter(|(_, (_, h))| h.start < end && h.end > start) {
                    tinted.push((i, egui::Rect::from_x_y_ranges(x(hit.start)..=x(hit.end.min(end)), band.y_range())));
                }
                start = end + usize::from(row.ends_with_newline);
            }
            start += 1;
        }
        if laid.turn.is_some() {
            // Words on their side: the box they are in.
            tinted = vec![(self.found.current.clamp(first, first + here - 1), rect)];
        }
        let yellow = style::theme(ui).yellow;
        for (i, words) in tinted {
            self.painter.rect_filled(words, 2, yellow.gamma_multiply(0.35));
            if i == self.found.current {
                self.painter.rect_stroke(words, 2, egui::Stroke::new(1.5, self.accent), egui::StrokeKind::Outside);
                if std::mem::take(&mut self.found.jump) {
                    // Not at the edge, nor under the search.
                    ui.scroll_to_rect(words.expand2(vec2(24.0, 60.0)), None);
                }
            }
        }
    }

    fn text(&mut self, ui: &mut egui::Ui, at: Spot, text: &mut Text, rect: egui::Rect) {
        self.tint(ui, at, text, rect);
        if text.is_editable() {
            if self.edit.as_ref().is_some_and(|e| e.at == at) {
                return self.editor(ui, text, rect);
            }
            let on = |p| {
                let laid = placed(&self.painter, text, rect, self.k);
                !text.is_empty() && laid.lines.iter().any(|(at, galley, _)| galley.rect.translate(at.to_vec2()).contains(p))
            };
            // The empty part of a box does not hide the words under it.
            if let Some(words) = self.pointer.filter(|p| rect.contains(*p)).map(on)
                && (words || self.under.as_ref().is_none_or(|u| !u.words))
            {
                self.under = Some(Under { at, rect, words });
                if text.is_empty() && !text.hint.is_empty() {
                    let mut hint = text.clone();
                    hint.insert(0, text.hint);
                    let mut faint = self.painter.clone();
                    faint.multiply_opacity(0.45);
                    placed(&faint, &hint, rect, self.k).paint(&faint);
                }
            }
        }
        if !text.is_empty() {
            placed(&self.painter, text, rect, self.k).paint(&self.painter);
        }
    }

    /// The text with the keyboard in it: egui's editor, over letters laid out as they are drawn.
    fn editor(&mut self, ui: &mut egui::Ui, text: &mut Text, rect: egui::Rect) {
        let (painter, k, id) = (&self.painter, self.k, self.id);
        let Some(edit) = self.edit.as_deref_mut() else { return };
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        if edit.away && ui.memory(|m| m.focused().is_none()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if edit.click.is_none() && !ui.memory(|m| m.has_focus(id)) {
            return placed(painter, text, rect, k).paint(painter);
        }
        let ppp = ui.pixels_per_point();
        // All that is drawn, past the box too: the editor cuts what is out of it.
        let bounds = |laid: &Laid| {
            let all = laid.lines.iter().fold(rect, |all, (at, galley, _)| all.union(galley.rect.translate(at.to_vec2())));
            egui::Rect::from_min_max((all.min * ppp).floor() / ppp, all.max)
        };
        if let Some(click) = edit.click.take() {
            let laid = placed(painter, text, rect, k);
            let area = bounds(&laid);
            let cursor = laid.joined(&text.string(), area, ppp).cursor_from_pos(click - area.min);
            state = Default::default();
            state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
            ui.memory_mut(|m| m.request_focus(id));
        }
        let cursor = state.cursor.char_range().unwrap_or_default();
        for (which, key) in [Key::B, Key::I, Key::U].into_iter().enumerate() {
            // Taken with nothing selected too: egui's own Ctrl+U takes the line out.
            if ui.input_mut(|i| !i.modifiers.alt && i.consume_key(Modifiers::COMMAND, key)) && !cursor.is_empty() {
                edit.past.done((text.lines.clone(), cursor));
                edit.last.1 = 0;
                text.restyle(chars(&cursor), which);
            }
        }
        state.store(ui.ctx(), id);
        ui.input_mut(|i| {
            // shortcut: Tab does nothing, make it change the level once one is missed (its looks are the layout's).
            i.consume_key(Modifiers::NONE, Key::Tab);
            for e in &mut i.events {
                if matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.shift_only()) {
                    *e = egui::Event::Text("\u{b}".into());
                }
            }
        });

        let area = bounds(&placed(painter, text, rect, k));
        let before = text.lines.clone();
        let string = text.string();
        let ink = color(text.lines.iter().flat_map(|l| &l.letters).next().unwrap_or(&text.lines[0].blank).color);
        let shared = RefCell::new(text);
        let mut typed = Typed { string: string.clone(), text: &shared, touched: false };
        let mut layouter =
            |_: &egui::Ui, typed: &dyn TextBuffer, _: f32| placed(painter, &shared.borrow(), rect, k).joined(typed.as_str(), area, ppp);
        let mut over = ui.new_child(egui::UiBuilder::new().max_rect(area));
        over.set_clip_rect(painter.clip_rect());
        let look = over.visuals_mut();
        // On the slide, whatever Pier's theme is.
        look.text_cursor.stroke.color = ink;
        look.selection.stroke.color = ink;
        look.selection.bg_fill = ink.gamma_multiply(0.25);
        let out = egui::TextEdit::multiline(&mut typed)
            .id(id)
            .font(FontId::proportional(1.0))
            .frame(egui::Frame::NONE)
            .align(Align2::LEFT_TOP)
            .desired_width(area.width())
            .desired_rows(1)
            .min_size(area.size())
            .lock_focus(true)
            .layouter(&mut layouter)
            .show(&mut over);
        for (at, sign, ink) in placed(painter, &shared.borrow(), rect, k).signs {
            painter.galley(at, sign, ink);
        }
        painter.rect_stroke(rect, 0, egui::Stroke::new(1.5, self.accent), egui::StrokeKind::Outside);
        // Pasted elsewhere, a line break is one there too.
        ui.output_mut(|o| {
            for command in &mut o.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    *text = text.replace('\u{b}', "\n");
                }
            }
        });
        // egui says so for a Delete at the end too, which takes nothing.
        if out.response.changed() && typed.touched {
            let (now, ime) = ui.input(|i| (i.time, i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)))));
            let by = typed.string.chars().count() as isize - string.chars().count() as isize;
            let kind = if ime { 1 } else { by * isize::from(by.abs() == 1) };
            // A word a step, as others do.
            let word = kind == 1 && string.chars().nth(chars(&cursor).start.wrapping_sub(1)).is_some_and(char::is_whitespace);
            if kind == 0 || word || kind != edit.last.1 || now - edit.last.0 > 1.0 {
                edit.past.done((before, cursor));
            }
            edit.last = (now, kind);
        }
    }
}

fn chars(range: &CCursorRange) -> Range<usize> {
    let [from, to] = range.sorted_cursors();
    from.index.0..to.index.0
}

/// A slide's text, as egui's editor changes it: each letter keeps its look.
struct Typed<'a, 'b> {
    string: String,
    text: &'a RefCell<&'b mut Text>,
    /// Something was put in or taken out, be it for the same letters.
    touched: bool,
}

impl TextBuffer for Typed<'_, '_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.string
    }

    fn insert_text(&mut self, words: &str, at: CharIndex) -> usize {
        let mut text = self.text.borrow_mut();
        let by = text.insert(at.0, words);
        self.touched |= by > 0;
        self.string = text.string();
        by
    }

    fn delete_char_range(&mut self, range: Range<CharIndex>) {
        self.delete_selected_ccursor_range([CCursor::new(range.start), CCursor::new(range.end)]);
    }

    fn delete_selected_ccursor_range(&mut self, [from, to]: [CCursor; 2]) -> CCursor {
        let mut text = self.text.borrow_mut();
        let at = text.delete(from.index.0..to.index.0);
        let string = text.string();
        self.touched |= string != self.string;
        self.string = string;
        CCursor { index: CharIndex(at), prefer_next_row: true }
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Typed<'static, 'static>>()
    }
}

/// A text laid out: its lines and their points or numbers, each with its place and its colour, and its height.
struct Laid {
    lines: Vec<(egui::Pos2, Arc<egui::Galley>, Color32)>,
    signs: Vec<(egui::Pos2, Arc<egui::Galley>, Color32)>,
    high: f32,
    /// How far it is turned, and around what.
    turn: Option<(f32, egui::Pos2)>,
}

impl Laid {
    fn paint(self, painter: &egui::Painter) {
        for (at, galley, ink) in self.signs.into_iter().chain(self.lines) {
            match self.turn {
                None => painter.galley(at, galley, ink),
                Some((angle, center)) => {
                    let at = center + egui::emath::Rot2::from_angle(angle) * (at - center);
                    painter.add(egui::epaint::TextShape::new(at, galley, ink).with_angle(angle));
                }
            }
        }
    }

    /// Its lines as one, for egui's editor: every row where it is drawn, seen from the corner of `area`.
    fn joined(&self, text: &str, area: egui::Rect, ppp: f32) -> Arc<egui::Galley> {
        let galleys: Vec<_> = self.lines.iter().map(|(_, galley, _)| galley.clone()).collect();
        // A job without a look is not painted.
        let job = LayoutJob::single_section(text.replace('\u{b}', "\n"), Default::default());
        let mut all = egui::Galley::concat(Arc::new(job), &galleys, ppp);
        let places = self.lines.iter().flat_map(|(at, galley, _)| {
            let by = (at.to_vec2() * ppp).round() / ppp - area.min.to_vec2();
            galley.rows.iter().map(move |row| row.pos + by)
        });
        all.mesh_bounds = egui::Rect::NOTHING;
        for (row, at) in all.rows.iter_mut().zip(places) {
            row.pos = at;
            all.mesh_bounds |= row.row.visuals.mesh_bounds.translate(at.to_vec2());
        }
        all.rect = egui::Rect::from_min_size(egui::Pos2::ZERO, area.size());
        Arc::new(all)
    }
}

/// `text` in lines of `width`, from the point 0. `by`: smaller letters than its own.
fn laid(painter: &egui::Painter, text: &Text, width: f32, k: f32, by: f32) -> Laid {
    let mut out = Laid { lines: Vec::with_capacity(text.lines.len()), signs: vec![], high: 0.0, turn: None };
    for (i, line) in text.lines.iter().enumerate() {
        let left = line.indent * k;
        let room = (width - left).max(10.0);
        let mut job = LayoutJob {
            wrap: TextWrapping::wrap_at_width(if text.wrap { room } else { f32::INFINITY }),
            halign: [egui::Align::LEFT, egui::Align::Center, egui::Align::RIGHT][(line.align * 2.0) as usize],
            keep_trailing_whitespace: true,
            ..Default::default()
        };
        let blank = std::slice::from_ref(&line.blank);
        for l in if line.letters.is_empty() { blank } else { &line.letters } {
            let family = if l.bold { style::bold() } else { egui::FontFamily::Proportional };
            // Pier's letters are a little wider than Office's.
            let size = (l.size * k * by * 0.94).max(1.0);
            let mut format = egui::TextFormat::simple(FontId::new(size, family), color(l.color));
            format.italics = l.italic;
            if l.underline {
                format.underline = egui::Stroke::new((size * 0.06).max(0.5), color(l.color));
            }
            job.append(&l.text, 0.0, format);
        }
        let ink = line.letters.first().map_or(Color32::BLACK, |l| color(l.color));
        let galley = painter.layout_job(job);
        if i > 0 {
            out.high += line.before * k * by;
        }
        if !line.sign.is_empty() {
            let sign = painter.layout_no_wrap(line.sign.clone(), FontId::proportional((line.size * k * by * 0.94).max(1.0)), ink);
            let hang = if line.indent > 0.0 { (line.size * 1.1).min(line.indent) * k } else { 0.0 };
            out.signs.push((pos2(left - hang, out.high), sign, ink));
        }
        let x = if text.wrap { left + room * line.align } else { width * line.align };
        let at = pos2(x, out.high);
        out.high += galley.size().y;
        out.lines.push((at, galley, ink));
    }
    out
}

/// `text` as it goes in `rect`.
fn placed(painter: &egui::Painter, text: &Text, rect: egui::Rect, k: f32) -> Laid {
    // On its side: laid out as if it was not, then turned around the middle.
    let center = rect.center();
    let rect = if text.turn % 2 == 1 { egui::Rect::from_center_size(center, vec2(rect.height(), rect.width())) } else { rect };
    let [l, t, r, b] = text.margin.map(|m| m * k);
    let room = egui::Rect::from_min_max(rect.min + vec2(l, t), rect.max - vec2(r, b));
    // As PowerPoint does, smaller when it does not fit: Pier's letters are not Office's.
    let mut out = laid(painter, text, room.width(), k, 1.0);
    for by in [0.94, 0.88, 0.8, 0.7] {
        if out.high <= room.height() * 1.03 || rect.height() < 4.0 {
            break;
        }
        out = laid(painter, text, room.width(), k, by);
    }
    let top = room.top() + ((room.height() - out.high) * text.anchor).max(if text.anchor > 0.0 { f32::NEG_INFINITY } else { 0.0 });
    for (at, ..) in out.lines.iter_mut().chain(&mut out.signs) {
        *at += vec2(room.left(), top);
    }
    out.turn = (text.turn != 0).then(|| (f32::from(text.turn) * std::f32::consts::FRAC_PI_2, center));
    out
}

#[cfg(test)]
mod tests {
    use super::super::behaviour::click_at;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::rc::Rc;

    const TALK: &str = "## Teas\n\n- **Mint** is first\n- Black\n\n|Tea|Price|\n|-|-|\n|Mint|3|\n\n## Second\n\nWords\n";

    /// The id of the file's search.
    const SEARCH: u64 = 7;

    /// A window 928 points wide with `text` as slides: they are 900 wide.
    fn open(text: &str) -> (Harness<'static>, Rc<RefCell<View>>, Vec<u8>) {
        let dir = std::env::temp_dir().join(format!("pier-slides-view-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.md"), text).unwrap();
        document::make(&dir.join("a.md"), &dir.join("a.pptx")).unwrap();
        let bytes = std::fs::read(dir.join("a.pptx")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let view = Rc::new(RefCell::new(View::new(read(&bytes))));
        let shown = view.clone();
        let mut zoom = 1.0;
        let mut h = Harness::builder().with_size(vec2(928.0, 700.0)).with_step_dt(1.0 / 60.0).build_ui(move |ui| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                style::apply(ui.ctx(), &Default::default());
            }
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(ui.ctx().content_rect()));
            let theme = style::theme(&ui);
            ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("test theme"), theme));
            shown.borrow_mut().show(&mut ui, &mut zoom, Path::new("a.pptx"), SEARCH);
        });
        h.run_steps(4);
        (h, view, bytes)
    }

    fn read(bytes: &[u8]) -> Deck {
        slides::read(&document::zip::Zip::new(bytes.to_vec()).unwrap()).unwrap()
    }

    /// Where a place of the slide, in its points, is on the screen.
    fn on(slide: usize, x: f32, y: f32) -> egui::Pos2 {
        let k = 900.0 / 960.0;
        pos2(14.0 + x * k, 14.0 + y * k + slide as f32 * (540.0 * k + 14.0))
    }

    fn said(view: &Rc<RefCell<View>>) -> String {
        slides::text(&view.borrow().deck)
    }

    fn press(h: &mut Harness<'_>, modifiers: Modifiers, key: Key) {
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
    }

    fn wheel(h: &mut Harness<'_>, by: f32) {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, by),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(60);
    }

    fn type_in(h: &mut Harness<'_>, text: &str) {
        for c in text.chars() {
            h.event(egui::Event::Text(c.into()));
            h.run_steps(1);
        }
    }

    #[test]
    fn a_title_is_clicked_typed_in_and_the_edit_undone() {
        let (mut h, view, bytes) = open(TALK);
        // At the end of the title.
        click_at(&mut h, on(0, 600.0, 66.0));
        h.run_steps(3);
        assert_eq!(h.get_by_role(egui::accesskit::Role::MultilineTextInput).accesskit_node().value().as_deref(), Some("Teas"));
        assert!(!view.borrow().dirty(), "clicked only");
        type_in(&mut h, " & coffée");
        assert!(view.borrow().dirty() && said(&view).starts_with("## Teas & coffée (slide 1)\n"), "{}", said(&view));
        // Ctrl+Z takes the last word, then the rest; Ctrl+Y brings them back.
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(said(&view).starts_with("## Teas & (slide 1)"), "{}", said(&view));
        press(&mut h, Modifiers::COMMAND, Key::Y);
        // Saved with the keyboard still in it.
        let saved = view.borrow().save(&bytes).unwrap();
        view.borrow_mut().saved();
        assert!(!view.borrow().dirty() && slides::text(&read(&saved)).starts_with("## Teas & coffée (slide 1)\n"));
        type_in(&mut h, "!");
        assert!(view.borrow().dirty());
        // Beside the slide: it ends.
        click_at(&mut h, pos2(5.0, 300.0));
        h.run_steps(3);
        assert!(h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_none());
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(said(&view).starts_with("## Teas (slide 1)") && view.borrow().dirty(), "the box's edit is one step");
        press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert!(said(&view).starts_with("## Teas & coffée! (slide 1)"));
        let saved = view.borrow().save(&bytes).unwrap();
        view.borrow_mut().saved();
        assert!(slides::text(&read(&saved)).starts_with("## Teas & coffée! (slide 1)") && !view.borrow().dirty());
        // Undone past the save, it is not as in the file; redone, it is.
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(view.borrow().dirty());
        press(&mut h, Modifiers::COMMAND, Key::Y);
        assert!(!view.borrow().dirty());
    }

    #[test]
    fn ctrl_f_goes_through_the_words_of_the_slides() {
        let (mut h, view, _) = open(&format!("{TALK}\n## Third\n\nWords\n\n## Fourth\n\nWords of mint, and mint again\n"));
        let tinted = |h: &Harness<'_>| {
            let t: style::Theme = h.ctx.data(|d| d.get_temp(egui::Id::NULL.with("test theme"))).unwrap();
            let is_so =
                |s: &&egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == t.yellow.gamma_multiply(0.35));
            let rects = h.output().shapes.iter().filter(is_so).map(|s| s.shape.visual_bounding_rect());
            rects.filter(|r| h.ctx.content_rect().contains_rect(*r)).collect::<Vec<_>>()
        };
        press(&mut h, Modifiers::COMMAND, Key::F);
        type_in(&mut h, "MINT");
        h.run_steps(3);
        assert!(h.query_by_label("1 / 4").is_some());
        let first = tinted(&h);
        // In the list and in the table, no wider than the word.
        assert!(first.len() == 2 && first.iter().all(|r| r.width() < 80.0), "{first:?}");
        for now in ["2 / 4", "3 / 4", "4 / 4"] {
            press(&mut h, Modifiers::NONE, Key::Enter);
            assert!(h.query_by_label(now).is_some());
        }
        h.run_steps(60);
        assert!(tinted(&h).len() == 2 && tinted(&h) != first, "the last slide came in sight");
        press(&mut h, Modifiers::NONE, Key::Enter);
        h.run_steps(60);
        assert!(h.query_by_label("1 / 4").is_some() && tinted(&h).len() == 2);
        h.hover_at(pos2(464.0, 350.0));
        wheel(&mut h, 3000.0);
        assert_eq!(tinted(&h), first);
        // Typed in a text: counted again. Escape closes the search first, and one goes on typing.
        click_at(&mut h, on(0, 600.0, 66.0));
        type_in(&mut h, " mint");
        h.run_steps(3);
        assert!(h.query_by_label("1 / 5").is_some());
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.query_by_label("1 / 5").is_none() && tinted(&h).is_empty() && view.borrow().edit.is_some());
        type_in(&mut h, "s");
        press(&mut h, Modifiers::COMMAND, Key::F);
        assert!(said(&view).starts_with("## Teas mints (slide 1)") && h.query_by_label("1 / 5").is_some());
        // On its side, the box is tinted.
        if let What::Text(title) = &mut view.borrow_mut().deck.slides[0].items.iter_mut().find(|i| i.place[1] < 60.0).unwrap().what {
            title.turn = 1;
        }
        h.run_steps(3);
        assert!(tinted(&h).iter().any(|r| r.width() > 200.0));
    }

    #[test]
    fn lines_words_and_cells() {
        let (mut h, view, bytes) = open(TALK);
        let list = |view: &Rc<RefCell<View>>| {
            view.borrow().deck.slides[0].items.iter().position(|i| matches!(&i.what, What::Text(t) if t.lines.len() > 1)).unwrap()
        };
        let [x, y, ..] = view.borrow().deck.slides[0].items[list(&view)].place;
        // A double click takes the word; what replaces it is bold as it was.
        let mint = on(0, x + 40.0, y + 12.0);
        click_at(&mut h, mint);
        click_at(&mut h, mint);
        type_in(&mut h, "Sage");
        press(&mut h, Modifiers::NONE, Key::End);
        press(&mut h, Modifiers::NONE, Key::Enter);
        type_in(&mut h, "Lime");
        press(&mut h, Modifiers::SHIFT, Key::Enter);
        type_in(&mut h, "x");
        press(&mut h, Modifiers::NONE, Key::Tab);
        press(&mut h, Modifiers::SHIFT, Key::Home);
        press(&mut h, Modifiers::COMMAND, Key::U);
        assert!(said(&view).contains("\n- Sage is first\n- Lime x\n- Black\n"), "{}", said(&view));
        // Escape ends it, then goes to what is under.
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_none());
        let (table, [x, y, w, _]) = view.borrow().deck.slides[0]
            .items
            .iter()
            .enumerate()
            .find(|(_, i)| matches!(i.what, What::Table { .. }))
            .map(|(n, i)| (n, i.place))
            .unwrap();
        click_at(&mut h, on(0, x + w - 12.0, y + 14.0));
        h.run_steps(2);
        assert_eq!(view.borrow().edit.as_ref().map(|e| e.at), Some((0, table, Some((0, 1)))));
        press(&mut h, Modifiers::COMMAND, Key::A);
        type_in(&mut h, "Cost");
        // Straight from one text to another.
        click_at(&mut h, on(1, 300.0, 66.0));
        type_in(&mut h, " one");
        let deck = read(&view.borrow().save(&bytes).unwrap());
        let text = slides::text(&deck);
        assert!(text.contains("|Tea|Cost|") && text.contains("## Second one (2)") && text == said(&view), "{text}");
        let What::Text(text) = &deck.slides[0].items[list(&view)].what else { panic!() };
        let looks: Vec<_> = text.lines[..2].iter().flat_map(|l| &l.letters).map(|l| (l.text.as_str(), l.bold, l.underline)).collect();
        assert_eq!(
            looks,
            [("Sage", true, false), (" is first", false, false), ("Lime", false, false), ("\n", false, false), ("x", false, true)]
        );
    }

    #[test]
    fn every_slide_is_reached_changed_and_saved() {
        let names = ["One", "Two", "Three", "Four", "Five"];
        let (mut h, view, bytes) = open(&names.map(|n| format!("## {n}\n\nWords\n\n")).concat());
        let step = on(1, 0.0, 0.0).y - on(0, 0.0, 0.0).y;
        for i in 0..names.len() {
            // The wheel stops at the end of the last slide.
            let down = (i as f32 * step).min(14.0 + names.len() as f32 * step - 700.0);
            click_at(&mut h, on(i, 600.0, 66.0) - vec2(0.0, down));
            type_in(&mut h, " more");
            wheel(&mut h, -step);
        }
        let text = slides::text(&read(&view.borrow().save(&bytes).unwrap()));
        assert!(names.iter().all(|n| text.contains(&format!("## {n} more ("))) && text == said(&view), "{text}");
        // Undone from the last to the first.
        for _ in names {
            click_at(&mut h, pos2(5.0, 300.0));
            press(&mut h, Modifiers::COMMAND, Key::Z);
        }
        assert!(!view.borrow().dirty() && !said(&view).contains("more"));
    }

    #[test]
    fn undo_goes_on_to_what_was_done_before() {
        let (mut h, view, _) = open(TALK);
        let twice = |h: &mut Harness<'_>| {
            click_at(h, on(0, 600.0, 66.0));
            type_in(h, " a");
            click_at(h, on(1, 600.0, 66.0));
            h.run_steps(3);
        };
        twice(&mut h);
        // Nothing was typed in the second: once is enough.
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(said(&view).starts_with("## Teas (slide 1)") && view.borrow().edit.is_none() && !view.borrow().dirty());
        press(&mut h, Modifiers::COMMAND, Key::Y);
        assert!(said(&view).starts_with("## Teas a (slide 1)"));
        // Its own first; nothing left to do again there leaves it open.
        click_at(&mut h, on(1, 600.0, 66.0));
        type_in(&mut h, "b");
        press(&mut h, Modifiers::COMMAND, Key::Y);
        assert!(view.borrow().edit.is_some() && said(&view).contains("## Secondb (2)"));
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(said(&view).contains("## Second (2)") && said(&view).starts_with("## Teas a (slide 1)"));
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(said(&view).starts_with("## Teas (slide 1)") && !view.borrow().dirty());
    }

    #[test]
    fn scrolled_out_of_sight_it_still_takes_what_is_typed() {
        let (mut h, view, _) = open(&["## One\n\nA\n\n", "## Two\n\nB\n\n", "## Three\n\nC\n\n", "## Four\n\nD\n"].concat());
        click_at(&mut h, on(0, 600.0, 66.0));
        type_in(&mut h, " a");
        wheel(&mut h, -1400.0);
        assert!(view.borrow().edit.as_ref().is_some_and(|e| e.away));
        wheel(&mut h, 1400.0);
        type_in(&mut h, "b");
        assert!(said(&view).starts_with("## One ab (slide 1)"), "{}", said(&view));
        // Undone from afar, it is shown.
        wheel(&mut h, -1400.0);
        press(&mut h, Modifiers::COMMAND, Key::Z);
        h.run_steps(60);
        assert!(!said(&view).contains("ab") && view.borrow().edit.as_ref().is_some_and(|e| !e.away));
        // A click elsewhere ends it there too.
        wheel(&mut h, -1400.0);
        click_at(&mut h, pos2(5.0, 300.0));
        h.run_steps(3);
        assert!(view.borrow().edit.is_none());
    }

    #[test]
    fn words_are_clicked_through_an_empty_part_and_nothing_deleted_is_no_change() {
        let (mut h, view, _) = open(TALK);
        let (title, list) = {
            let items = &mut view.borrow_mut().deck.slides[0].items;
            let title = items.iter().position(|i| matches!(&i.what, What::Text(t) if t.string() == "Teas")).unwrap();
            let list = items.iter().position(|i| matches!(&i.what, What::Text(t) if t.lines.len() > 1)).unwrap();
            assert!(title < list);
            items.retain(|i| !matches!(i.what, What::Table { .. }));
            items[title].place = [60.0, 300.0, 500.0, 60.0];
            items[list].place = [60.0, 150.0, 500.0, 300.0];
            (title, list)
        };
        h.run_steps(2);
        for (x, y, item) in [(80.0, 330.0, title), (500.0, 420.0, list), (100.0, 160.0, list)] {
            click_at(&mut h, on(0, x, y));
            h.run_steps(3);
            assert_eq!(view.borrow().edit.as_ref().map(|e| e.at.1), Some(item), "{x} {y}");
            press(&mut h, Modifiers::CTRL, Key::End);
            press(&mut h, Modifiers::NONE, Key::Delete);
            press(&mut h, Modifiers::CTRL, Key::Home);
            press(&mut h, Modifiers::NONE, Key::Backspace);
            assert!(!view.borrow().dirty());
            press(&mut h, Modifiers::NONE, Key::Escape);
        }
    }

    /// Letters must not move when the editor opens on them.
    #[test]
    fn the_editor_has_each_letter_where_it_was_drawn() {
        let (mut h, _view, _) = open(TALK);
        let letters = |h: &Harness<'_>| {
            let mut all = vec![];
            for clipped in &h.output().shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    for row in &text.galley.rows {
                        let at = text.pos.round_to_pixels(1.0) + row.pos.to_vec2();
                        all.extend(
                            row.glyphs.iter().filter(|g| !g.chr.is_whitespace()).map(|g| (g.chr, (at + g.pos.to_vec2()).to_string())),
                        );
                    }
                }
            }
            all.sort();
            all
        };
        use egui::emath::GuiRounding;
        let before = letters(&h);
        for at in [on(0, 100.0, 66.0), on(0, 100.0, 130.0), on(0, 900.0, 260.0)] {
            click_at(&mut h, at);
            h.run_steps(3);
            assert_eq!(letters(&h), before);
        }
    }
}
