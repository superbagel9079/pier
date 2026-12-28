//! An Excel file shown as a grid, and edited in place.

use super::document_view::color;
use super::style;
use eframe::egui::{self, Align2, Color32, FontId, RichText, pos2, vec2};
use pier::document;
use pier::document::sheet::edit::{Edit, Held, Way};
use pier::document::sheet::{self, Area, Book, Place, State, Value};
use std::path::Path;
use std::time::{Duration, Instant};

/// An Excel row, and the head with its column's letters.
const ROW: f32 = 22.0;
const HEAD: f32 = 22.0;
/// The time a frame gives to the cells to work out again out of sight.
const WORK: Duration = Duration::from_millis(2);

/// The cell being written in.
struct Draft {
    sheet: usize,
    at: Place,
    /// What it held.
    was: String,
    /// Begun by typing: the arrows go to another cell, not in the words.
    arrows: bool,
}

/// What a key does in the grid.
enum Act {
    /// So many rows and columns further; true to select up to there.
    Go(isize, isize, bool),
    Cancel,
    Write,
    Empty,
    Undo,
    Redo,
    All,
    /// True to cut.
    Copy(bool),
    Paste(String),
}

/// The cells last copied here.
struct Copied {
    /// As they went to the clipboard.
    text: String,
    sheet: usize,
    area: Area,
    /// Each row and what its cells hold: formulas, numbers with all their digits.
    rows: Vec<(usize, Vec<Held>)>,
    /// The change that took them away, when they were cut.
    cut: Option<u64>,
}

/// An open Excel file.
pub struct View {
    edit: Box<Edit>,
    /// The sheet in sight.
    at: usize,
    /// The cells selected in it: the one that is written in, where the selection began, and the one it goes to.
    cells: Option<Area>,
    draft: Option<Draft>,
    /// The letters of the field over the cell. It has the keyboard before any is typed, so the first one, or the first
    /// accent, is not lost.
    text: String,
    /// Why the last change was not made.
    said: String,
    copied: Option<Copied>,
    /// Keys pressed after letters in the same frame: the field reads the letters first.
    later: Vec<egui::Event>,
    /// The keyboard is to be given back to the grid.
    focus: bool,
    /// The cell to bring in sight.
    go: Option<Place>,
    /// The rows and the columns that fill the window, and those one went to: the grid has them, empty or not.
    fill: Place,
    reach: Place,
}

impl View {
    pub fn new(book: Book) -> Self {
        Self::with(book, way())
    }

    fn with(book: Book, way: Way) -> Self {
        Self {
            edit: Edit::new(book, way).into(),
            at: 0,
            cells: None,
            draft: None,
            text: String::new(),
            said: String::new(),
            copied: None,
            later: vec![],
            focus: false,
            go: None,
            fill: (0, 0),
            reach: (0, 0),
        }
    }

    /// Read again from the disk: at the same place as `old`.
    pub fn after(mut self, old: Self) -> Self {
        // A sheet may have been added before it.
        let now = |s: usize| self.edit.book.sheets.iter().position(|sheet| sheet.name == old.edit.book.sheets[s].name);
        let copied = old.copied.and_then(|c| Some(Copied { sheet: now(c.sheet)?, ..c }));
        let at = now(old.at);
        (self.copied, self.reach) = (copied, old.reach);
        self.at = at.unwrap_or(old.at.min(self.edit.book.sheets.len() - 1));
        self.cells = old.cells.filter(|_| at.is_some());
        if old.draft.is_some() {
            self.begin(None);
        }
        self
    }

    fn is_written(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| d.was != self.text)
    }

    /// Whether it holds edits that are not in the file.
    pub fn dirty(&self) -> bool {
        self.edit.dirty() || self.is_written()
    }

    /// The whole file with the edits in it, the one in course too; `bytes`: the file as it was read.
    pub fn save(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        match self.draft.as_ref().filter(|_| self.is_written()) {
            Some(draft) => {
                let mut edit = self.edit.clone();
                edit.put(draft.sheet, [(draft.at, self.text.clone())])?;
                edit.save(bytes)
            }
            None => self.edit.save(bytes),
        }
    }

    /// What `save` gave is on the disk; the next one starts again from the file as it was read.
    pub fn saved(&mut self) {
        self.commit();
        self.edit.saved();
    }

    /// The columns up to the last that holds something.
    fn widest(&self) -> usize {
        self.edit.book.sheets[self.at].rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// The most rows and columns: Excel's, but under a sheet read in part, what comes next is not known.
    fn most(&self) -> Place {
        let sheet = &self.edit.book.sheets[self.at];
        (if sheet.cut { sheet.rows.len().max(1) } else { sheet::ROWS }, sheet::COLUMNS)
    }

    /// The rows and the columns one scrolls through: some empty ones after the last, to go on writing.
    fn scrolled(&self) -> Place {
        let (sheet, most) = (&self.edit.book.sheets[self.at], self.most());
        let (lines, columns) = (sheet.rows.len().max(20) + 5, self.widest().max(8) + 2);
        (lines.max(self.reach.0).min(most.0), columns.max(self.reach.1).min(most.1))
    }

    /// The rows and the columns drawn: up to the edges of the window at least.
    fn size(&self) -> Place {
        let (scrolled, most) = (self.scrolled(), self.most());
        (scrolled.0.max(self.fill.0).min(most.0), scrolled.1.max(self.fill.1).min(most.1))
    }

    fn reached(&mut self, at: Place) {
        self.reach = (self.reach.0.max(at.0 + 1), self.reach.1.max(at.1 + 1));
    }

    /// The first cell that shows.
    fn first(&self) -> Place {
        let sheet = &self.edit.book.sheets[self.at];
        (sheet.row(0), (0..sheet::COLUMNS).find(|c| sheet.widths.get(c) != Some(&0.0)).unwrap_or(0))
    }

    /// Whether some of these rows do not show.
    fn hides(&self, from: usize, to: usize) -> bool {
        let sheet = &self.edit.book.sheets[self.at];
        sheet.line(to + 1) - sheet.line(from) < to + 1 - from
    }

    /// The first cell and the last one of those selected.
    fn selected(&self) -> Option<Area> {
        let (a, b) = self.cells?;
        // A merged cell is taken whole.
        let (a, b) = (self.edit.whole(self.at, a), self.edit.whole(self.at, b));
        // It may go on far after the last column drawn, up to Excel's own.
        let (from, (lines, columns)) = ((a.0.0.min(b.0.0), a.0.1.min(b.0.1)), self.size());
        Some((from, (a.1.0.max(b.1.0).min(lines - 1).max(from.0), a.1.1.max(b.1.1).min(columns - 1).max(from.1))))
    }

    /// Begins to write in the selected cell.
    fn begin(&mut self, text: Option<String>) {
        let Some((at, _)) = self.cells else { return };
        let was = self.edit.said(self.at, at);
        self.text = text.unwrap_or_else(|| was.clone());
        self.draft = Some(Draft { sheet: self.at, at, was, arrows: false });
        self.said.clear();
        self.go = Some(at);
        self.reached(at);
    }

    /// Puts what is being written in its cell. False when it cannot be: it stays there to be corrected.
    fn commit(&mut self) -> bool {
        if let Some(draft) = self.draft.as_ref().filter(|_| self.is_written())
            && let Err(why) = self.edit.put(draft.sheet, [(draft.at, self.text.clone())])
        {
            self.said = why;
            self.focus = true;
            return false;
        }
        if self.draft.take().is_some() {
            self.text.clear();
        }
        true
    }

    fn act_of(&self, event: &egui::Event) -> Option<Act> {
        use egui::{Event, Key};
        let writing = self.draft.as_ref();
        let (key, held) = match event {
            Event::Copy | Event::Cut if writing.is_none() => return Some(Act::Copy(*event == Event::Cut)),
            Event::Paste(text) if writing.is_none() => return Some(Act::Paste(text.clone())),
            Event::Key { key, modifiers, pressed: true, .. } => (*key, *modifiers),
            _ => return None,
        };
        // Alt with Ctrl is AltGr, which writes letters.
        let ctrl = held.command && !held.alt;
        let by = if held.shift { -1 } else { 1 };
        let arrows = writing.is_none_or(|d| d.arrows && !held.shift && !ctrl) && !held.alt;
        Some(match key {
            Key::Enter if !held.alt => Act::Go(by, 0, false),
            Key::Tab if !ctrl => Act::Go(0, by, false),
            Key::ArrowUp if arrows => Act::Go(-1, 0, held.shift),
            Key::ArrowDown if arrows => Act::Go(1, 0, held.shift),
            Key::ArrowLeft if arrows => Act::Go(0, -1, held.shift),
            Key::ArrowRight if arrows => Act::Go(0, 1, held.shift),
            Key::Escape if writing.is_some() => Act::Cancel,
            _ if writing.is_some() => return None,
            Key::F2 => Act::Write,
            Key::Delete | Key::Backspace => Act::Empty,
            Key::Z if ctrl && !held.shift => Act::Undo,
            Key::Y | Key::Z if ctrl => Act::Redo,
            Key::A if ctrl => Act::All,
            _ => return None,
        })
    }

    fn act(&mut self, ctx: &egui::Context, field: egui::Id, act: Act) {
        self.said.clear();
        let Some((from, end)) = self.cells else { return };
        match act {
            Act::Go(down, right, more) => {
                if !self.commit() {
                    return;
                }
                // Past the edge of the window, the grid goes on.
                let (lines, columns) = self.most();
                let at = if more { end } else { from };
                let ((top, left), (bottom, last)) = self.edit.whole(self.at, at);
                let next = |by: isize, now: usize, first: usize, last: usize, end: usize| match by {
                    0 => now,
                    1 => (last + 1).min(end - 1),
                    _ => first.saturating_sub(1),
                };
                let mut r = next(down, at.0, top, bottom, lines);
                let mut c = next(right, at.1, left, last, columns);
                // Hidden rows and columns are gone over; with none that shows after them, one stays.
                let sheet = &self.edit.book.sheets[self.at];
                if down != 0 && sheet.is_hidden(r) {
                    let line = sheet.line(r);
                    let near = if down > 0 { Some(line) } else { line.checked_sub(1) };
                    r = near.map(|line| sheet.row(line)).filter(|r| *r < lines).unwrap_or(at.0);
                }
                let is_hidden = |c: usize| sheet.widths.get(&c) == Some(&0.0);
                while right != 0 && is_hidden(c) && c > 0 && c + 1 < columns {
                    c = c.saturating_add_signed(right);
                }
                if right != 0 && is_hidden(c) {
                    c = at.1;
                }
                let to = self.edit.whole(self.at, (r, c)).0;
                self.cells = Some((if more { from } else { to }, to));
                (self.go, self.focus) = (Some(to), true);
                self.reached(to);
            }
            Act::Cancel => {
                self.draft = None;
                self.text.clear();
                self.focus = true;
            }
            Act::Write => {
                self.begin(None);
                end_of(ctx, field, &self.text);
                self.focus = true;
            }
            Act::Empty => self.done(|view, (a, b)| view.edit.clear(view.at, a, b)),
            Act::Undo | Act::Redo => {
                let done = if matches!(act, Act::Undo) { self.edit.undo() } else { self.edit.redo() };
                if let Some((sheet, (a, b))) = done {
                    (self.at, self.cells, self.go) = (sheet, Some((a, b)), Some(a));
                }
                // The cells cut are back: pasted now, they are copied.
                let now = self.edit.now();
                self.copied.iter_mut().for_each(|c| c.cut = c.cut.filter(|cut| now >= *cut));
            }
            Act::All => {
                let (lines, columns) = self.size();
                self.cells = Some((self.first(), (lines - 1, columns - 1)));
            }
            Act::Copy(cut) => self.done(|view, area| {
                if cut && view.hides(area.0.0, area.1.0) {
                    return Err("Some of these rows are hidden: copy them, or show them in Excel first".into());
                }
                view.copy(ctx, area);
                if cut {
                    view.edit.clear(view.at, area.0, area.1)?;
                    let now = view.edit.now();
                    view.copied.iter_mut().for_each(|c| c.cut = Some(now));
                }
                Ok(())
            }),
            Act::Paste(text) => self.done(|view, area| view.paste(&text, area)),
        }
    }

    /// Changes the selected cells; why it could not be done is said.
    fn done(&mut self, change: impl FnOnce(&mut Self, Area) -> Result<(), String>) {
        if let Some(area) = self.selected()
            && let Err(why) = change(self, area)
        {
            self.said = why;
        }
    }

    /// What the cells that show hold, row by row.
    fn held(&self, (a, b): Area) -> Vec<(usize, Vec<Held>)> {
        let sheet = &self.edit.book.sheets[self.at];
        let last = b.0.min(sheet.rows.len().max(1) - 1).max(a.0);
        let rows = (a.0..=last).filter(|r| !sheet.is_hidden(*r));
        let right = b.1.min(self.widest().max(1) - 1).max(a.1);
        rows.map(|r| (r, (a.1..=right).map(|c| self.edit.held(self.at, (r, c))).collect())).collect()
    }

    /// Copied as a table: pasted in Excel or in a message, each value keeps its place.
    fn copy(&mut self, ctx: &egui::Context, area: Area) {
        let rows = self.held(area);
        let shown = |r: usize, held: &[Held]| {
            let columns = area.0.1..area.0.1 + held.len();
            columns.map(|c| self.edit.clip(self.at, (r, c)).replace(['\n', '\t'], " ")).collect::<Vec<_>>().join("\t")
        };
        let text = rows.iter().map(|(r, held)| shown(*r, held)).collect::<Vec<_>>().join("\n");
        ctx.copy_text(text.clone());
        self.copied = Some(Copied { text, sheet: self.at, area, rows, cut: None });
    }

    fn paste(&mut self, text: &str, (start, end): Area) -> Result<(), String> {
        let mine = self.copied.as_ref().filter(|c| c.text == text);
        let cut = mine.filter(|c| c.cut.is_some()).map(|c| (c.sheet, c.area));
        let other: Vec<_>;
        let rows = match mine {
            Some(copied) => &copied.rows,
            None => {
                other = sheet::split(text, '\t').into_iter().map(|row| (0, row.into_iter().map(Held::from).collect())).collect();
                &other
            }
        };
        // One value goes in every cell selected.
        let fill = cut.is_none() && matches!(&rows[..], [(_, row)] if row.len() == 1);
        let size = if fill {
            (end.0 - start.0 + 1, end.1 - start.1 + 1)
        } else {
            (rows.len(), rows.iter().map(|row| row.1.len()).max().unwrap_or(0))
        };
        let last = (start.0 + size.0.max(1) - 1, start.1 + size.1.max(1) - 1);
        if !fill && self.hides(start.0, last.0) {
            return Err("Some rows there are hidden: what they hold would be lost".into());
        }
        let mut cells = vec![];
        for r in 0..size.0 {
            let (from, row) = &rows[if fill { 0 } else { r }];
            for c in 0..if fill { size.1 } else { row.len() } {
                let (at, k) = ((start.0 + r, start.1 + c), if fill { 0 } else { c });
                if fill && (self.edit.whole(self.at, at).0 != at || self.hides(at.0, at.0)) {
                    continue;
                }
                let mut held = row[k].clone();
                // As Excel: a formula copied reads the cells beside its new place.
                if let Some(copied) = mine.filter(|_| cut.is_none() && held.said.starts_with('=')) {
                    let by = (at.0 as isize - *from as isize, at.1 as isize - (copied.area.0.1 + k) as isize);
                    held.said = sheet::moved(&held.said, by.0, by.1);
                }
                cells.push((at, held));
            }
        }
        match cut {
            // The formulas that read the cells cut follow them. Pasted once more, they are copied from here.
            Some(from) => {
                self.edit.carry(from, (self.at, start), cells)?;
                let (sheet, rows) = (self.at, self.held((start, last)));
                self.copied.iter_mut().for_each(|c| (c.sheet, c.area, c.rows, c.cut) = (sheet, (start, last), rows.clone(), None));
            }
            None => self.edit.put(self.at, cells)?,
        }
        self.cells = Some((start, last));
        Ok(())
    }

    /// The keys that are for the grid are taken before the field reads the others.
    fn keys(&mut self, ui: &egui::Ui, field: egui::Id) {
        use egui::Event;
        let mut events = std::mem::take(&mut self.later);
        ui.input_mut(|i| events.append(&mut i.events));
        let mut kept = Vec::with_capacity(events.len());
        let mut letters = false;
        for event in events {
            let is_key = matches!(event, Event::Text(_) | Event::Ime(_) | Event::Copy | Event::Cut | Event::Paste(_))
                || matches!(event, Event::Key { pressed: true, .. });
            if !is_key {
                kept.push(event);
            } else if !self.later.is_empty() {
                self.later.push(event);
            } else if let Some(act) = self.act_of(&event) {
                if letters { self.later.push(event) } else { self.act(ui.ctx(), field, act) }
            } else {
                letters = true;
                kept.push(event);
            }
        }
        ui.input_mut(|i| i.events = kept);
        if !self.later.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    /// The line above the grid: the cell selected and what is written in it.
    fn bar(&mut self, ui: &mut egui::Ui, id: egui::Id) {
        let t = style::theme(ui);
        let Some((at, _)) = self.cells else {
            let said = if self.edit.book.cut { "Too big: only its first rows show. " } else { "" };
            let hint = "Click a cell to see what it holds, type to change it, drag to select.";
            ui.add(egui::Label::new(RichText::new(format!("{said}{hint}")).small().color(t.dim)).truncate());
            return;
        };
        ui.label(RichText::new(format!("{}{}", sheet::column(at.1), at.0 + 1)).small().color(t.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cell = self.edit.book.sheets[self.at].rows.get(at.0).and_then(|row| row.get(at.1));
            let waits = cell.is_some_and(|c| c.state == State::Unknown) && self.draft.is_none();
            let note = if self.said.is_empty() && waits { "Excel will work it out as it opens the file" } else { &self.said };
            if !note.is_empty() {
                let color = if self.said.is_empty() { t.dim } else { t.yellow };
                let most = ui.available_width() * 0.6;
                ui.scope(|ui| {
                    ui.set_max_width(most);
                    ui.add(egui::Label::new(RichText::new(note).small().color(color)).truncate());
                });
            }
            let mut held = if self.draft.is_none() { self.edit.said(self.at, at) } else { String::new() };
            let text = if self.draft.is_none() { &mut held } else { &mut self.text };
            if self.draft.is_none() && !ui.memory(|m| m.has_focus(id)) {
                egui::text_edit::TextEditState::default().store(ui.ctx(), id);
            }
            ui.spacing_mut().interact_size.y = 0.0;
            // On one line, those of the cell too.
            let mut in_line = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
                let text = text.as_str().replace('\n', " ");
                ui.painter().layout_no_wrap(text, egui::TextStyle::Small.resolve(ui.style()), t.fg)
            };
            let field = egui::TextEdit::singleline(text)
                .id(id)
                .layouter(&mut in_line)
                .frame(egui::Frame::new().fill(t.wash(0.04)).corner_radius(4).inner_margin(egui::Margin::symmetric(6, 1)))
                .event_filter(FILTER)
                .desired_width(f32::INFINITY)
                .show(ui);
            // Read out as what it holds.
            let held = text.clone();
            ui.ctx().accesskit_node_builder(id, |node| node.set_label(held));
            if self.focus {
                // The key just pressed leaves it for the grid.
            } else if field.response.has_focus() && self.draft.is_none() {
                self.begin(None);
            } else if let Some(draft) = self.draft.as_mut().filter(|_| field.response.has_focus()) {
                draft.arrows = false;
            }
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, path: &Path) {
        // The field has the file's own name for its text: Ctrl+S is for the file whose field has the keyboard.
        let field = egui::Id::NULL.with(("file_editor", path));
        let bar = egui::Id::NULL.with(("file_bar", path));
        let focus = ui.memory(|m| m.focused());
        let here = focus == Some(field) || focus == Some(bar);
        if here {
            self.keys(ui, field);
        } else {
            self.later.clear();
        }
        // Of one height, whatever is in it: the grid under it does not move.
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), egui::Sense::hover());
        let line = egui::UiBuilder::new().max_rect(line).layout(egui::Layout::left_to_right(egui::Align::Center));
        self.bar(&mut ui.new_child(line), bar);
        self.grid(ui, path, field);
        // Last: a field leaves the keyboard to what is clicked, here the cells around it.
        if std::mem::take(&mut self.focus) {
            ui.memory_mut(|m| m.request_focus(field));
            ui.ctx().request_repaint();
        }
        // Left for something else in Pier: as a click on another cell.
        let focus = ui.memory(|m| m.focused());
        if self.draft.is_some() && focus != Some(field) && focus != Some(bar) {
            self.commit();
            self.focus = false;
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, path: &Path, field: egui::Id) {
        let t = style::theme(ui);
        let small = egui::TextStyle::Small.resolve(ui.style());
        let sheet = &self.edit.book.sheets[self.at];
        let tabs = if self.edit.book.sheets.len() > 1 { 34.0 } else { 0.0 };
        let room = ui.available_rect_before_wrap();
        let grid = egui::Rect::from_min_max(room.min, pos2(room.right(), room.bottom() - tabs));
        let body = egui::TextStyle::Body.resolve(ui.style());
        let font = FontId::proportional((body.size - 0.5).max(9.0));
        let letter = font.size * 0.56;
        let scrolled = self.scrolled();
        self.fill.0 = sheet.row((grid.height() / ROW).ceil().max(1.0) as usize - 1) + 1;
        let lines = self.size().0;
        // Where each column starts.
        let mut lefts = vec![0.0f32];
        while lefts.len() <= sheet::COLUMNS && (lefts.len() <= scrolled.1 || lefts[lefts.len() - 1] < grid.width()) {
            let c = lefts.len() - 1;
            let width =
                sheet.widths.get(&c).map_or(9.0 * letter + 8.0, |w| if *w == 0.0 { 0.0 } else { (w * letter + 8.0).clamp(18.0, 480.0) });
            lefts.push(lefts[c] + width);
        }
        self.fill.1 = lefts.len() - 1;
        let columns = self.size().1;
        let side = small.size * 0.62 * lines.to_string().len() as f32 + 16.0;
        let line = egui::Stroke::new(1.0, t.line);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(grid));
        let area = egui::ScrollArea::both().id_salt(("sheet", path, self.at)).auto_shrink(false);
        inner.spacing_mut().scroll.fade.strength = 0.0;
        let out = area.show_viewport(&mut inner, |ui, view| {
            // A line is a row that shows: those hidden take no room.
            let sheet = &self.edit.book.sheets[self.at];
            let count = sheet.line(lines);
            // What only fills the window is cut at its edge: there is nothing to scroll to.
            let size = vec2(side + lefts[scrolled.1], HEAD + sheet.line(scrolled.0) as f32 * ROW);
            let (all, response) = ui.allocate_exact_size(size.max(view.size()), egui::Sense::click_and_drag());
            let origin = all.min + vec2(side, HEAD);
            let clip = ui.clip_rect();
            let first = ((view.top() / ROW) as usize).min(count);
            let last = (((view.bottom() - HEAD) / ROW).ceil().max(0.0) as usize).min(count);
            let rows: Vec<usize> = (first..last).map(|line| sheet.row(line)).collect();
            let shown = |c: &usize| lefts[c + 1] > view.left() && lefts[*c] < view.right();
            let columns_shown: Vec<usize> = (0..columns).filter(shown).collect();
            // The pointer: a cell, then those up to where it is dragged; on a head, its whole column or row.
            let is_down = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
            // The other buttons do nothing here, the keyboard stays.
            self.focus |= response.secondary_clicked() || response.middle_clicked();
            if let Some(p) = response.interact_pointer_pos().filter(|_| is_down || response.clicked()) {
                let (pressed, shift, start) = ui.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift, i.pointer.press_origin()));
                self.focus = true;
                if pressed {
                    self.said.clear();
                    self.commit();
                }
                if self.draft.is_none() {
                    let start = start.unwrap_or(p);
                    let (above, beside) = (start.y < clip.top() + HEAD, start.x < clip.left() + side);
                    let line = (((p.y - origin.y) / ROW).max(0.0) as usize).min(count.max(1) - 1);
                    let r = self.edit.book.sheets[self.at].row(line).min(lines - 1);
                    let c = lefts.partition_point(|x| *x <= p.x - origin.x).saturating_sub(1).min(columns - 1);
                    let far = (if above { lines - 1 } else { r }, if beside { columns - 1 } else { c });
                    let top = self.first();
                    let near = self.edit.whole(self.at, (if above { top.0 } else { r }, if beside { top.1 } else { c })).0;
                    let far = if above || beside { far } else { near };
                    self.reached(near);
                    self.cells = Some((self.cells.filter(|_| !pressed || shift).map_or(near, |s| s.0), far));
                    if response.double_clicked() && !above && !beside {
                        self.begin(None);
                        end_of(ui.ctx(), field, &self.text);
                    }
                }
            }
            // What the last change asks for: first what shows.
            let shown = columns_shown.first().map_or(0..0, |first| *first..columns_shown.last().unwrap_or(first) + 1);
            let sight = rows.first().map_or(0..0, |first| *first..rows.last().unwrap_or(first) + 1);
            if self.edit.work(Some((self.at, sight.clone(), shown)), Instant::now() + WORK) {
                ui.ctx().request_repaint();
            }
            let book = &self.edit.book;
            let sheet = &book.sheets[self.at];
            let selected = self.selected();
            let place = |r: usize, c: usize| {
                let (c, y) = (c.min(columns - 1), |r: usize| sheet.line(r) as f32 * ROW);
                egui::Rect::from_min_max(origin + vec2(lefts[c], y(r)), origin + vec2(lefts[c + 1], y(r + 1)))
            };
            let whole = |at: Place| {
                let (a, b) = self.edit.whole(self.at, at);
                place(a.0, a.1).union(place(b.0, b.1))
            };
            let active = self.cells.map(|(at, _)| whole(at));
            if let Some(mut to) = self.go.take().map(whole) {
                to.min -= vec2(side, HEAD); // not under the letters and the numbers
                ui.scroll_to_rect(to, None);
            }
            let painter = ui.painter().with_clip_rect(egui::Rect::from_min_max(clip.min + vec2(side, HEAD), clip.max));
            for &r in &rows {
                let row = sheet.rows.get(r).map(Vec::as_slice).unwrap_or_default();
                for &c in &columns_shown {
                    if let Some(fill) = row.get(c).and_then(|cell| book.looks.get(cell.look as usize)?.fill) {
                        painter.rect_filled(place(r, c), 0, color(fill));
                    }
                }
            }
            // Cells shown as one: their background is whole, and no line crosses them.
            let merges: Vec<Area> = sheet.merges.iter().filter(|m| m.0.0 < sight.end && m.1.0 >= sight.start).copied().collect();
            let areas: Vec<egui::Rect> = merges.iter().map(|&(a, b)| place(a.0, a.1).union(place(b.0, b.1))).collect();
            for (&(a, _), rect) in merges.iter().zip(&areas) {
                let look = sheet.rows.get(a.0).and_then(|row| book.looks.get(row.get(a.1)?.look as usize));
                if let Some(fill) = look.and_then(|l| l.fill) {
                    painter.rect_filled(rect.intersect(clip), 0, color(fill));
                }
            }
            for &c in &columns_shown {
                let x = origin.x + lefts[c + 1];
                let over = areas.iter().filter(|a| a.left() < x - 0.5 && a.right() > x + 0.5).map(|a| a.y_range());
                around(clip.y_range(), over.collect(), |y| _ = painter.vline(x, y, line));
            }
            for under in first + 1..=last {
                let y = origin.y + under as f32 * ROW;
                let over = areas.iter().filter(|a| a.top() < y - 0.5 && a.bottom() > y + 0.5).map(|a| a.x_range());
                around(clip.x_range(), over.collect(), |x| _ = painter.hline(x, y, line));
            }
            if let Some((a, b)) = selected {
                let rect = place(a.0, a.1).union(place(b.0, b.1));
                painter.rect(rect, 0, t.accent.gamma_multiply(0.14), egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
                // Among many, the one that is written in.
                if let Some(rect) = active.filter(|_| a != b) {
                    painter.rect_stroke(rect, 0, egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
                }
            }
            // The words of a tall merged cell show when its first row is out of sight.
            let above = merges.iter().map(|m| m.0).filter(|at| at.0 < sight.start || sheet.is_hidden(at.0));
            let above = above.map(|at| (at.0, at.1..at.1 + 1));
            for (r, cells) in rows.iter().map(|r| (*r, 0..columns)).chain(above) {
                let row = sheet.rows.get(r).map(Vec::as_slice).unwrap_or_default();
                for c in cells.start..cells.end.min(row.len()) {
                    let cell = &row[c];
                    if cell.text.is_empty() {
                        continue;
                    }
                    let merged = merges.iter().find(|(a, b)| (a.0..=b.0).contains(&r) && (a.1..=b.1).contains(&c));
                    let mut rect = match merged {
                        Some((a, _)) if *a != (r, c) => continue,
                        Some((a, b)) => place(a.0, a.1).union(place(b.0, b.1)),
                        None => place(r, c),
                    };
                    if rect.width() <= 0.0 || rect.height() <= 0.0 {
                        continue;
                    }
                    let look = book.looks.get(cell.look as usize);
                    let align = look.and_then(|l| l.align.as_deref());
                    let right = align == Some("right") || (align.is_none() && matches!(cell.value, Value::Number(_)));
                    let centre = align.is_some_and(|a| a.starts_with("center"));
                    // Words go on over the empty cells after them, as in Excel.
                    if !right && !centre && merged.is_none() && matches!(cell.value, Value::Text(_)) {
                        let next = (c + 1..columns).find(|n| row.get(*n).is_some_and(|cell| !cell.text.is_empty())).unwrap_or(columns);
                        rect.max.x = place(r, next - 1).right();
                    }
                    if !rect.intersects(clip) {
                        continue;
                    }
                    let ink = match look {
                        // On its own background, its own colour, or one that reads there.
                        Some(l) if l.fill.is_some() => l.color.map_or_else(
                            || if document::is_dark(l.fill.unwrap_or_default()) { Color32::WHITE } else { Color32::from_gray(25) },
                            color,
                        ),
                        // On Pier's, black would not show in a dark theme.
                        Some(l) => l.color.filter(|c| c.iter().max() != c.iter().min()).map_or(t.fg, color),
                        None => t.fg,
                    };
                    // Not sure any more: Excel will work it out.
                    let ink = if cell.state == State::Known { ink } else { ink.gamma_multiply(0.55) };
                    let family = if look.is_some_and(|l| l.bold) { style::bold() } else { font.family.clone() };
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        cell.text.lines().next().unwrap_or_default().chars().take(400).collect(),
                        FontId::new(font.size, family),
                        ink,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 10.0).max(4.0));
                    let galley = painter.layout_job(job);
                    let x = if right {
                        rect.right() - 5.0 - galley.size().x
                    } else if centre {
                        rect.center().x - galley.size().x / 2.0
                    } else {
                        rect.left() + 5.0
                    };
                    painter.with_clip_rect(rect.intersect(painter.clip_rect())).galley(
                        pos2(x, rect.center().y - galley.size().y / 2.0),
                        galley,
                        ink,
                    );
                }
            }
            if let Some(rect) = active {
                self.field(ui, field, rect, painter.clip_rect(), &font);
            }
            // The letters and the numbers, always in sight.
            let back = t.card;
            let heads = ui.painter();
            heads.rect_filled(egui::Rect::from_min_max(clip.min, pos2(clip.right(), clip.top() + HEAD)), 0, back);
            heads.rect_filled(egui::Rect::from_min_max(clip.min, pos2(clip.left() + side, clip.bottom())), 0, back);
            let in_it = |v: usize, a: usize, b: usize| (a..=b).contains(&v);
            let over = ui.painter().with_clip_rect(egui::Rect::from_min_max(pos2(clip.left() + side, clip.top()), clip.max));
            for &c in &columns_shown {
                let on = selected.is_some_and(|(a, b)| in_it(c, a.1, b.1));
                let centre = pos2(origin.x + (lefts[c] + lefts[c + 1]) / 2.0, clip.top() + HEAD / 2.0);
                if lefts[c + 1] - lefts[c] > 8.0 {
                    over.text(centre, Align2::CENTER_CENTER, sheet::column(c), small.clone(), if on { t.accent } else { t.dim });
                }
                over.vline(origin.x + lefts[c + 1], clip.top()..=clip.top() + HEAD, line);
            }
            let beside = ui.painter().with_clip_rect(egui::Rect::from_min_max(pos2(clip.left(), clip.top() + HEAD), clip.max));
            for (line, r) in (first..).zip(&rows) {
                let on = selected.is_some_and(|(a, b)| in_it(*r, a.0, b.0));
                let end = pos2(clip.left() + side - 8.0, origin.y + (line as f32 + 0.5) * ROW);
                beside.text(end, Align2::RIGHT_CENTER, (r + 1).to_string(), small.clone(), if on { t.accent } else { t.dim });
            }
            heads.hline(clip.x_range(), clip.top() + HEAD, line);
            heads.vline(clip.left() + side, clip.y_range(), line);
        });
        style::scroll_rail(&inner, &out, [true, true]);
        if tabs > 0.0 {
            let place = egui::Rect::from_min_max(pos2(room.left(), room.bottom() - tabs + 6.0), room.max);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
            egui::ScrollArea::horizontal().id_salt(("sheets", path)).show(&mut ui, |ui| {
                let names: Vec<(usize, &str)> = self.edit.book.sheets.iter().enumerate().map(|(i, s)| (i, s.name.as_str())).collect();
                let mut at = self.at;
                style::segmented(ui, &mut at, &names);
                if at != self.at && self.commit() {
                    (self.at, self.cells, self.reach) = (at, None, (0, 0));
                }
            });
        }
    }

    /// The field over the selected cell. Until a letter is typed it is there but not seen, and leaves the pointer to the
    /// cells.
    fn field(&mut self, ui: &mut egui::Ui, id: egui::Id, cell: egui::Rect, clip: egui::Rect, font: &FontId) {
        let t = style::theme(ui);
        let writing = self.draft.is_some();
        let under = ui.painter().with_clip_rect(clip).add(egui::Shape::Noop);
        let top = ((ROW - ui.fonts_mut(|f| f.row_height(font))) / 2.0).round();
        let at = cell.min + vec2(5.0, top);
        // As wide as its words, up to the edge.
        let words = ui.painter().layout_no_wrap(self.text.clone(), font.clone(), t.fg).size().x + 6.0;
        let width = words.min(clip.right() - at.x - 6.0).max(cell.width() - 10.0).max(24.0);
        let mut over = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(at, vec2(width, ROW))));
        over.set_clip_rect(if writing { clip } else { egui::Rect::from_min_size(at, vec2(1.0, 1.0)).intersect(clip) });
        over.spacing_mut().interact_size.y = 0.0; // no taller than its lines
        if !writing {
            let cursor = &mut over.visuals_mut().text_cursor;
            (cursor.stroke.color, cursor.blink) = (Color32::TRANSPARENT, false);
            // Ctrl+Z in it is for the words of this cell only.
            egui::text_edit::TextEditState::default().store(ui.ctx(), id);
        }
        let out = egui::TextEdit::multiline(&mut self.text)
            .id(id)
            .font(font.clone())
            .text_color(t.fg)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_rows(1)
            .desired_width(width)
            .event_filter(egui::EventFilter { escape: writing, ..FILTER })
            .return_key(egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::Enter))
            .show(&mut over);
        if writing {
            let rect = cell.union(out.response.rect.expand2(vec2(5.0, top)));
            let line = egui::Stroke::new(1.5, t.accent);
            ui.painter().set(under, egui::epaint::RectShape::new(rect, 0, t.bg, line, egui::StrokeKind::Inside));
        } else if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            self.begin(Some(text));
            self.draft.iter_mut().for_each(|d| d.arrows = true);
            ui.ctx().request_repaint();
        }
    }
}

const FILTER: egui::EventFilter = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };

/// Draws a line of the grid over `all`, but where it would cross one of `holes`.
fn around(all: egui::Rangef, mut holes: Vec<egui::Rangef>, mut draw: impl FnMut(egui::Rangef)) {
    holes.sort_by(|a, b| a.min.total_cmp(&b.min));
    let mut from = all.min;
    for hole in holes {
        if hole.min > from {
            draw(egui::Rangef::new(from, hole.min.min(all.max)));
        }
        from = from.max(hole.max);
    }
    if from < all.max {
        draw(egui::Rangef::new(from, all.max));
    }
}

/// The cursor after the last letter of a field.
fn end_of(ctx: &egui::Context, field: egui::Id, text: &str) {
    let mut state = egui::text_edit::TextEditState::default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(text.chars().count()))));
    state.store(ctx, field);
}

/// How this computer writes numbers and days.
fn way() -> Way {
    let first = |name: &str, letters: &str| setting(name).chars().find(|c| letters.contains(*c));
    Way { comma: first("sDecimal", ",.") == Some(','), month_first: first("sShortDate", "dMy") == Some('M') }
}

/// One of Windows' settings of the region.
#[cfg(windows)]
fn setting(name: &str) -> String {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Control Panel\International"), wide(name));
    let mut text = [0u16; 80];
    let mut size = (text.len() * 2) as u32;
    // SAFETY: reads one short string into a local buffer whose size is given; the names are NUL-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status == 0 { String::from_utf16_lossy(&text).trim_end_matches('\0').into() } else { String::new() }
}

#[cfg(not(windows))]
fn setting(_: &str) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const PATH: &str = "C:/work/teas.xlsx";

    fn file(text: &str) -> Vec<u8> {
        document::roomy(|| sheet::make(&Default::default(), text, false, "x", &mut vec![])).unwrap()
    }

    fn view(bytes: &[u8]) -> View {
        // As in France, whatever this computer has.
        let way = Way { comma: true, month_first: false };
        View::with(document::roomy(|| sheet::read(&document::zip::Zip::new(bytes.to_vec())?)).unwrap(), way)
    }

    fn harness(view: View) -> Harness<'static, View> {
        let show = |ui: &mut egui::Ui, view: &mut View| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                style::apply(ui.ctx(), &Default::default());
            }
            view.show(ui, Path::new(PATH));
        };
        let mut h = Harness::builder().with_size([900.0, 600.0]).with_step_dt(1.0 / 60.0).build_ui_state(show, view);
        h.run_steps(2);
        h
    }

    /// The place of a cell in the window; all the columns are as wide here.
    fn click(h: &mut Harness<'_, View>, r: usize, c: usize) {
        h.state_mut().cells = Some(((r, c), (r, c)));
        h.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("file_editor", Path::new(PATH)))));
        h.run_steps(2);
    }

    fn press(h: &mut Harness<'_, View>, modifiers: Modifiers, key: Key) {
        h.key_press_modifiers(modifiers, key);
        h.run_steps(2);
    }

    fn write(h: &mut Harness<'_, View>, text: &str) {
        h.event(Event::Text(text.into()));
        h.run_steps(2);
    }

    fn text(h: &Harness<'_, View>, r: usize, c: usize) -> String {
        let view = h.state();
        view.edit.book.sheets[view.at].rows.get(r).and_then(|row| row.get(c)).map(|c| c.text.clone()).unwrap_or_default()
    }

    const TEAS: &str = "## Teas\n|Tea|Price|Sum|\n|-|-|-|\n|Mint|3|=B2*2|\n|Black|4|=B3*2|\n## All\n|Sum|\n|-|\n|=SUM(Teas!C2:C3)|\n";

    #[test]
    fn a_cell_is_written_in_with_the_keys_of_excel() {
        let bytes = file(TEAS);
        let mut h = harness(view(&bytes));
        click(&mut h, 1, 1);
        // Typing takes the place of what was there, and the arrows leave the cell.
        write(&mut h, "1");
        write(&mut h, "0");
        assert!(h.state().dirty() && text(&h, 1, 2) == "6");
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        assert_eq!((text(&h, 1, 2), h.state().cells), ("20".into(), Some(((2, 1), (2, 1)))));
        // F2 goes on with it, the arrows move in the words.
        press(&mut h, Modifiers::NONE, Key::F2);
        write(&mut h, "2");
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        write(&mut h, "0");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((text(&h, 2, 1), text(&h, 2, 2), h.state().cells), ("402".into(), "804".into(), Some(((3, 1), (3, 1)))));
        // Letters, Enter, letters and Tab, all in one frame.
        let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        for event in [Event::Text("a".into()), key(Key::Enter), Event::Text("é€".into()), key(Key::Tab), Event::Text("c".into())] {
            h.event(event);
        }
        h.run_steps(4);
        assert_eq!((text(&h, 3, 1), text(&h, 4, 1), h.state().text.as_str()), ("a".into(), "é€".into(), "c"));
        // Escape leaves the cell as it was; then what was done is taken back, one step for each.
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.state().draft.is_none() && text(&h, 4, 2).is_empty());
        for _ in 0..3 {
            press(&mut h, Modifiers::COMMAND, Key::Z);
        }
        assert_eq!(
            (text(&h, 4, 1), text(&h, 3, 1), text(&h, 2, 2), text(&h, 1, 2)),
            (String::new(), String::new(), "8".into(), "20".into())
        );
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!(!h.state().dirty() && text(&h, 1, 2) == "6");
        press(&mut h, Modifiers::COMMAND, Key::Y);
        press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert_eq!((text(&h, 1, 1), text(&h, 2, 1)), ("10".into(), "402".into()));
        // A formula with a mistake stays to be corrected, wherever one clicks.
        click(&mut h, 5, 0);
        write(&mut h, "=SUM(B2");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert!(h.state().said.contains("not complete") && h.state().text == "=SUM(B2" && h.state().save(&bytes).is_err());
        write(&mut h, ":B3)");
        press(&mut h, Modifiers::SHIFT, Key::Enter);
        assert_eq!((text(&h, 5, 0), h.state().cells), ("412".into(), Some(((4, 0), (4, 0)))));
        press(&mut h, Modifiers::NONE, Key::Delete);
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        press(&mut h, Modifiers::NONE, Key::Backspace);
        assert_eq!(text(&h, 5, 0), "");
    }

    #[test]
    fn cells_are_copied_cut_and_pasted_with_what_they_hold() {
        let mut h = harness(view(&file(TEAS)));
        click(&mut h, 1, 2);
        let copied = |h: &mut Harness<'_, View>, event: Event| {
            h.event(event);
            h.step();
            let commands = &h.output().platform_output.commands;
            commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).unwrap()
        };
        let shown = copied(&mut h, Event::Copy);
        assert_eq!(shown, "6");
        // The formula, for its new row; then one value in all the cells selected.
        h.state_mut().cells = Some(((3, 2), (4, 2)));
        h.event(Event::Paste(shown));
        h.run_steps(2);
        assert_eq!((h.state().edit.said(0, (3, 2)), h.state().edit.said(0, (4, 2))), ("=B4*2".into(), "=B5*2".into()));
        // From elsewhere: a table.
        click(&mut h, 3, 0);
        h.event(Event::Paste("Rose\t2,5\r\n\"a \"\"b\"\"\nc\"\t7%\r\n".into()));
        h.run_steps(2);
        assert_eq!((text(&h, 3, 2), text(&h, 4, 0), text(&h, 4, 1)), ("5".into(), "a \"b\"\nc".into(), "7%".into()));
        assert_eq!(h.state().cells, Some(((3, 0), (4, 1))));
        // Past the last row, the sheet grows. Cut, a formula reads the same cells as before.
        let cut = copied(&mut h, Event::Cut);
        assert_eq!((cut.as_str(), text(&h, 3, 0)), ("Rose\t2,5\na \"b\" c\t7%", String::new()));
        let (lines, columns) = h.state().scrolled();
        click(&mut h, lines - 1, columns - 1);
        h.event(Event::Paste(cut));
        h.run_steps(2);
        assert_eq!((text(&h, lines, columns - 1), text(&h, lines, columns)), ("a \"b\"\nc".into(), "7%".into()));
        assert!(h.state().scrolled() == (lines + 6, columns + 3));
        for _ in 0..4 {
            press(&mut h, Modifiers::COMMAND, Key::Z);
        }
        assert!(!h.state().dirty() && text(&h, 3, 2).is_empty());
    }

    #[test]
    fn cells_fill_the_window_and_go_on_past_it() {
        let mut h = harness(view(&file(TEAS)));
        h.set_size(vec2(1600.0, 1200.0));
        h.run_steps(3);
        // To the right and the bottom edges, with nothing more to scroll to.
        let (lines, columns) = h.state().size();
        assert!(lines >= 50 && columns >= 20 && h.state().scrolled() == (25, 10), "{lines} {columns}");
        assert!(h.query_by_label("Click a cell to see what it holds, type to change it, drag to select.").is_some());
        // All of it copied: only what holds something.
        click(&mut h, 0, 0);
        press(&mut h, Modifiers::COMMAND, Key::A);
        h.event(Event::Copy);
        h.run_steps(2);
        assert_eq!(h.state().copied.as_ref().unwrap().text.lines().next(), Some("Tea\tPrice\tSum"));
        // One goes on with the arrows, and writes there.
        click(&mut h, lines - 1, columns - 1);
        for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight] {
            press(&mut h, Modifiers::NONE, key);
        }
        write(&mut h, "far");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(text(&h, lines + 1, columns), "far");
        assert_eq!(h.state().cells, Some(((lines + 2, columns), (lines + 2, columns))));
    }

    #[test]
    fn a_selection_is_written_in_where_it_began() {
        let mut h = harness(view(&file(TEAS)));
        click(&mut h, 1, 1);
        press(&mut h, Modifiers::SHIFT, Key::ArrowDown);
        assert_eq!(h.state().cells, Some(((1, 1), (2, 1))));
        write(&mut h, "7");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((text(&h, 1, 1), text(&h, 2, 1), h.state().cells), ("7".into(), "4".into(), Some(((2, 1), (2, 1)))));
        // Another button of the mouse selects nothing, and the keyboard stays.
        let at = h.get_by_label_contains("4").rect().left_bottom() + vec2(60.0, 120.0);
        h.hover_at(at);
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
            h.run_steps(2);
        }
        press(&mut h, Modifiers::NONE, Key::Delete);
        assert_eq!((text(&h, 2, 1), h.state().cells), (String::new(), Some(((2, 1), (2, 1)))));
        // An equal sign alone is not left behind.
        write(&mut h, "=");
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert!(h.state().draft.is_some() && h.state().said.contains("not complete"));
    }

    #[test]
    fn formulas_follow_the_cells_cut_and_not_the_ones_copied() {
        let mut h = harness(view(&file(TEAS)));
        let paste = |h: &mut Harness<'_, View>, r: usize, c: usize| {
            click(h, r, c);
            let text = h.state().copied.as_ref().unwrap().text.clone();
            h.event(Event::Paste(text));
            h.run_steps(2);
        };
        let said = |h: &Harness<'_, View>, r: usize, c: usize| h.state().edit.said(0, (r, c));
        click(&mut h, 1, 1);
        h.event(Event::Cut);
        h.run_steps(2);
        paste(&mut h, 6, 0);
        assert_eq!((said(&h, 6, 0), said(&h, 1, 2), text(&h, 1, 2)), ("3".into(), "=A7*2".into(), "6".into()));
        // Pasted again, it is a copy: the formula stays with the first.
        paste(&mut h, 7, 0);
        assert_eq!((said(&h, 7, 0), said(&h, 1, 2)), ("3".into(), "=A7*2".into()));
        // Cut then taken back: a copy too.
        click(&mut h, 2, 1);
        h.event(Event::Cut);
        h.run_steps(2);
        press(&mut h, Modifiers::COMMAND, Key::Z);
        paste(&mut h, 8, 0);
        assert_eq!((said(&h, 2, 1), said(&h, 8, 0), said(&h, 2, 2)), ("4".into(), "4".into(), "=B3*2".into()));
    }

    #[test]
    fn what_is_hidden_is_neither_shown_nor_written_in() {
        let zip = |bytes: &[u8], from: &str, to: &str| {
            let part = "xl/worksheets/sheet1.xml";
            let zip = document::zip::Zip::new(bytes.to_vec()).unwrap();
            let xml = zip.text(part).unwrap();
            assert!(xml.contains(from), "{xml}");
            zip.with(&[(part, Some(xml.replace(from, to).into_bytes()))])
        };
        let bytes = zip(&file(TEAS), "<row r=\"2\"", "<row hidden=\"1\" r=\"2\"");
        let mut h = harness(view(&bytes));
        h.state_mut().edit.book.sheets[0].widths.insert(0, 0.0);
        click(&mut h, 0, 1);
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        assert_eq!(h.state().cells, Some(((2, 1), (2, 1))));
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(h.state().cells, Some(((2, 1), (2, 1))), "column A is hidden");
        press(&mut h, Modifiers::NONE, Key::ArrowUp);
        press(&mut h, Modifiers::COMMAND, Key::A);
        assert_eq!(h.state().cells.unwrap().0, (0, 1));
        press(&mut h, Modifiers::NONE, Key::Delete);
        assert_eq!((text(&h, 1, 1), text(&h, 2, 1)), ("3".into(), String::new()));
        press(&mut h, Modifiers::COMMAND, Key::Z);
        // A table pasted over it would write where one does not see.
        click(&mut h, 0, 1);
        h.event(Event::Paste("a\nb\nc".into()));
        h.run_steps(2);
        assert!(h.state().said.contains("hidden") && text(&h, 1, 1) == "3");
    }

    #[test]
    fn a_file_read_again_keeps_the_sheet_and_the_cell() {
        let mut old = view(&file(TEAS));
        old.cells = Some(((1, 1), (1, 1)));
        old.begin(None);
        let new = view(&file(&format!("## First\n|a|\n|-|\n|b|\n{TEAS}"))).after(old);
        assert_eq!((new.at, new.cells, new.text.as_str()), (1, Some(((1, 1), (1, 1))), "3"));
        assert!(new.draft.is_some() && !new.dirty());
    }

    #[test]
    fn each_sheet_is_written_in_and_saved() {
        let bytes = file(TEAS);
        let mut h = harness(view(&bytes));
        click(&mut h, 1, 1);
        write(&mut h, "30");
        // The other sheet: what was being written is kept, and its sum follows.
        h.get_by_label("All").click();
        h.run_steps(4);
        assert_eq!((h.state().at, text(&h, 1, 0)), (1, "68".into()));
        click(&mut h, 3, 0);
        write(&mut h, "Paid");
        assert!(h.state().dirty());
        // Saved with the word not yet entered.
        let new = h.state().save(&bytes).unwrap();
        h.state_mut().saved();
        assert!(!h.state().dirty());
        let again = view(&new);
        let shown = |s: usize, r: usize, c: usize| again.edit.book.sheets[s].rows[r][c].text.clone();
        assert_eq!(
            (shown(0, 1, 1), shown(0, 1, 2), shown(1, 1, 0), shown(1, 3, 0)),
            ("30".into(), "60".into(), "68".into(), "Paid".into())
        );
        // Taken back from the other sheet: the one it was in is shown.
        h.run_steps(2);
        for _ in 0..2 {
            press(&mut h, Modifiers::COMMAND, Key::Z);
        }
        assert_eq!((h.state().at, text(&h, 1, 1), h.state().cells), (0, "3".into(), Some(((1, 1), (1, 1)))));
        assert!(h.state().dirty(), "the file has them");
        let back = view(&h.state().save(&bytes).unwrap());
        assert_eq!((&back.edit.book.sheets[0].rows[1][1].text, back.edit.book.sheets[1].rows.len()), (&"3".into(), 2));
    }

    #[test]
    fn the_pointer_and_the_line_above_write_too() {
        let mut h = harness(view(&file(TEAS)));
        let hint = h.get_by_label_contains("Click a cell").rect();
        // Under the letters and the first row, after the numbers.
        let mint = hint.left_bottom() + vec2(60.0, 57.0);
        let click = |h: &mut Harness<'_, View>, at: egui::Pos2| {
            h.hover_at(at);
            h.run_steps(1);
            for pressed in [true, false] {
                h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
                h.run_steps(1);
            }
        };
        click(&mut h, mint);
        click(&mut h, mint);
        assert_eq!((h.state().cells, h.state().text.as_str()), (Some(((1, 0), (1, 0))), "Mint"));
        h.run_steps(2);
        write(&mut h, "s");
        click(&mut h, mint + vec2(0.0, ROW));
        assert_eq!((text(&h, 1, 0), h.state().cells), ("Mints".into(), Some(((2, 0), (2, 0)))));
        // A head: its whole column.
        click(&mut h, mint - vec2(0.0, ROW * 2.0));
        assert_eq!(h.state().cells, Some(((0, 0), (h.state().size().0 - 1, 0))));
        // The line above.
        click(&mut h, mint);
        let line = h.get_by_label("Mints").rect();
        click(&mut h, line.right_center() - vec2(4.0, 0.0));
        h.run_steps(2);
        write(&mut h, "!");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((text(&h, 1, 0), h.state().cells), ("Mints!".into(), Some(((2, 0), (2, 0)))));
        write(&mut h, "x");
        assert_eq!(h.state().text, "x", "the grid has the keyboard again");
    }

    #[test]
    fn a_cell_left_is_kept_and_a_wide_one_is_no_harm() {
        let mut h = harness(view(&file(TEAS)));
        click(&mut h, 1, 1);
        write(&mut h, "9");
        // The keyboard goes elsewhere in Pier.
        h.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL));
        h.run_steps(2);
        assert!(h.state().draft.is_none() && text(&h, 1, 2) == "18");
        // Merged up to Excel's last column.
        h.state_mut().edit.book.sheets[0].merges.push(((1, 0), (1, sheet::COLUMNS - 1)));
        click(&mut h, 1, 5);
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert_eq!(h.state().cells, Some(((1, 0), (1, 0))));
        press(&mut h, Modifiers::NONE, Key::Delete);
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        assert_eq!((text(&h, 1, 0), text(&h, 1, 1), h.state().cells), (String::new(), "9".into(), Some(((2, 0), (2, 0)))));
    }

    #[test]
    fn ctrl_s_writes_every_sheet_in_the_file() {
        use super::super::files_view::FilePage;
        let dir = std::env::temp_dir().join(format!("pier-sheets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("teas.xlsx");
        std::fs::write(&path, file(TEAS)).unwrap();
        let page = FilePage::open(path.clone(), dir.clone(), None);
        let (mut h, _app) = super::super::preview::harness_app(
            Harness::builder(),
            1.0,
            vec2(1200.0, 800.0),
            true,
            |_| {},
            |app| {
                app.ws.tabs = vec![pier::workspace::Tab::offline("C:/work/blog")];
                app.files.push(page);
                app.show_file(0);
            },
        );
        for _ in 0..200 {
            h.run_steps(2);
            if h.query_by_label_contains("Click a cell").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Under the letters and the first row, after the numbers.
        let click_and_write = |h: &mut Harness<'_>, text: &str| {
            let at = h.get_by_label_contains("Click a cell").rect().left_bottom() + vec2(60.0, 57.0);
            super::super::behaviour::click_at(h, at);
            h.event(egui::Event::Text(text.into()));
            h.run_steps(2);
        };
        click_and_write(&mut h, "Rose");
        h.get_by_label("All").click();
        h.run_steps(4);
        click_and_write(&mut h, "total");
        h.key_press_modifiers(Modifiers::COMMAND, Key::S);
        h.run_steps(3);
        let saved = view(&std::fs::read(&path).unwrap());
        let shown = |s: usize| saved.edit.book.sheets[s].rows[1][0].text.clone();
        assert_eq!((shown(0), shown(1)), ("Rose".into(), "total".into()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
