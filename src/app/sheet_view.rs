//! An Excel file shown as a grid, and edited in place.

use super::document_view::color;
use super::{icons, menu, style};
use eframe::egui::{self, Align2, Color32, FontId, RichText, pos2, vec2};
use pier::document;
use pier::document::sheet::edit::{Axis, Edit, Held, Way};
use pier::document::sheet::{self, Area, Book, Place, State, Value};
use std::ops::Range;
use std::path::Path;
use std::time::{Duration, Instant};

/// An Excel row, and the head with its column's letters.
const ROW: f32 = 22.0;
const HEAD: f32 = 22.0;
/// The line above the grid.
const LINE: f32 = 20.0;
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
    /// The line above the grid has the keyboard, not the field over the cell.
    in_bar: bool,
    /// The cell the pointer was pressed on, to put its name in the formula.
    from: Option<Place>,
    /// The formula with the last name put in so, and where it is: another takes its place until something is typed.
    named: Option<(String, Range<usize>)>,
}

/// What Ctrl+F looks for in the book, a part of it at each frame.
#[derive(Default)]
struct Sought {
    /// In lower case.
    words: String,
    /// The change of the book after which they were looked for.
    now: u64,
    /// The sheet and the row to go on from.
    next: Place,
    /// The sheet and the place of each cell that has them, in order.
    found: Vec<(usize, Place)>,
    /// The one shown.
    current: usize,
    /// The words are new: the first cell found from the selected one is to be shown.
    jump: bool,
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
    /// The rows and the columns up to a page after those in sight, and those one went to: the grid has them, empty or not.
    fill: Place,
    reach: Place,
    sought: Sought,
    /// The column made wider or narrower by the pointer, and its width now.
    sizing: Option<(usize, f32)>,
    /// What the right-click menu is about: the rows, the columns, or both.
    asked: (bool, bool),
    /// The search is open.
    finding: bool,
    /// The last change of the book whose formulas are all worked out.
    worked: Option<u64>,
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
            sought: Sought::default(),
            sizing: None,
            asked: (true, true),
            finding: false,
            worked: None,
        }
    }

    /// Read again from the disk: at the same place as `old`.
    pub fn after(mut self, old: Self) -> Self {
        // A sheet may have been added before it.
        let now = |s: usize| self.edit.book.sheets.iter().position(|sheet| sheet.name == old.edit.book.sheets[s].name);
        let copied = old.copied.and_then(|c| Some(Copied { sheet: now(c.sheet)?, ..c }));
        // A formula may have been taken to another sheet than its own.
        let from = old.draft.as_ref().map_or(old.at, |d| d.sheet);
        let at = now(from);
        (self.copied, self.reach, self.finding) = (copied, old.reach, old.finding);
        self.sought.words = old.sought.words;
        self.at = at.unwrap_or(from.min(self.edit.book.sheets.len() - 1));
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

    /// The rows and the columns there are at least: some empty ones after the last, to go on writing.
    fn scrolled(&self) -> Place {
        let (sheet, most) = (&self.edit.book.sheets[self.at], self.most());
        let (lines, columns) = (sheet.rows.len().max(20) + 5, self.widest().max(8) + 2);
        (lines.max(self.reach.0).min(most.0), columns.max(self.reach.1).min(most.1))
    }

    /// The rows and the columns one scrolls through: always some after those in sight, as in Excel.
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
        self.draft = Some(Draft { sheet: self.at, at, was, arrows: false, in_bar: false, from: None, named: None });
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
        self.leave();
        true
    }

    /// Nothing is being written any more. The sheet of the cell is shown again, when its formula was taken to another.
    fn leave(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        self.text.clear();
        if draft.sheet != self.at {
            (self.at, self.reach, self.go) = (draft.sheet, (0, 0), Some(draft.at));
            self.reached(draft.at);
        }
    }

    /// Whether the sheet in sight is not the one of the cell being written in.
    fn is_away(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| d.sheet != self.at)
    }

    /// Where the name of a cell clicked goes in the formula being written, when one can go where its cursor is; `id`: the
    /// field that has it.
    fn slot(&self, ctx: &egui::Context, id: egui::Id) -> Option<Range<usize>> {
        let (draft, text) = (self.draft.as_ref()?, self.text.as_str());
        let cursor = egui::text_edit::TextEditState::load(ctx, id)?.cursor.char_range()?;
        let byte = |c: egui::text::CCursor| text.char_indices().nth(c.index.0).map_or(text.len(), |(i, _)| i);
        let [from, to] = cursor.sorted_cursors().map(byte);
        let slot = match &draft.named {
            Some((said, last)) if said == text && from == to && to == last.end => last.clone(),
            _ if takes_name(&text[..from], &text[to..]) => from..to,
            _ => return None,
        };
        // The other end of a range is on the sheet of the first.
        if let Some(first) = text[..slot.start].trim_end().strip_suffix(':') {
            let first = reads(first).pop().filter(|r| r.0.end == first.len())?;
            return self.is_in_sight(first.1.as_deref()).then_some(slot);
        }
        Some(slot)
    }

    /// Whether what the formula being written reads is on the sheet in sight; `name`: the sheet it says.
    fn is_in_sight(&self, name: Option<&str>) -> bool {
        match name {
            Some(name) => name.to_lowercase() == self.edit.book.sheets[self.at].name.to_lowercase(),
            None => !self.is_away(),
        }
    }

    /// Writes in the formula the name of the cells from one to the other, or of the whole columns or rows they are in.
    fn point(&mut self, ctx: &egui::Context, id: egui::Id, (from, to): Area, (columns, rows): (bool, bool)) {
        let Some(slot) = self.slot(ctx, id) else { return };
        let (a, b) = (self.edit.whole(self.at, from), self.edit.whole(self.at, to));
        let cell = |r: usize, c: usize| format!("{}{}", sheet::column(c), r + 1);
        let mut name = match (columns, rows) {
            (true, true) => format!("A:{}", sheet::column(sheet::COLUMNS - 1)),
            (true, false) => format!("{}:{}", sheet::column(from.1.min(to.1)), sheet::column(from.1.max(to.1))),
            (false, true) => format!("{}:{}", from.0.min(to.0) + 1, from.0.max(to.0) + 1),
            _ if a == b => cell(a.0.0, a.0.1),
            _ => {
                let last = cell(a.1.0.max(b.1.0), a.1.1.max(b.1.1));
                format!("{}:{last}", cell(a.0.0.min(b.0.0), a.0.1.min(b.0.1)))
            }
        };
        if self.is_away() && !self.text[..slot.start].trim_end().ends_with(':') {
            name = format!("{}!{name}", quoted(&self.edit.book.sheets[self.at].name));
        }
        if self.text[slot.clone()] == name {
            return;
        }
        self.text.replace_range(slot.clone(), &name);
        let slot = slot.start..slot.start + name.len();
        let end = self.text[..slot.end].chars().count();
        // Not a new state: Ctrl+Z goes back to what was typed.
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
        state.store(ctx, id);
        if let Some(draft) = &mut self.draft {
            draft.named = Some((self.text.clone(), slot));
        }
        self.said.clear();
        ctx.request_repaint();
    }

    /// Looks for `words` from now on, in all the sheets.
    fn seek(&mut self, words: &str) {
        let words = words.trim().to_lowercase();
        if self.sought.words != words {
            self.sought = Sought { words, now: self.edit.now(), jump: true, ..Default::default() };
        }
    }

    /// Looks for the words in some more cells; true when there are others to look in.
    fn look(&mut self) -> bool {
        let (sought, edit, now) = (&mut self.sought, &self.edit, self.edit.now());
        if sought.words.is_empty() {
            return false;
        }
        // Until it is worked out again, a formula shows what it gave before.
        if self.worked != Some(now) {
            return true;
        }
        if sought.now != now {
            (sought.now, sought.next) = (now, (0, 0));
            sought.found.clear();
        }
        let until = Instant::now() + WORK;
        let has = |text: &str| text.to_lowercase().contains(&sought.words);
        while let Some(sheet) = edit.book.sheets.get(sought.next.0) {
            let (s, r) = sought.next;
            let Some(row) = sheet.rows.get(r) else {
                sought.next = (s + 1, 0);
                continue;
            };
            for (c, cell) in row.iter().enumerate() {
                // A number is shown in the way of its cell, not as it is written.
                let holds = || cell.formula.is_some() || matches!(cell.value, Value::Number(_));
                let shows = || !sheet.is_hidden(r) && sheet.widths.get(&c) != Some(&0.0) && edit.whole(s, (r, c)).0 == (r, c);
                if (has(&cell.text) || holds() && has(&edit.said(s, (r, c)))) && shows() {
                    sought.found.push((s, (r, c)));
                }
            }
            sought.next.1 += 1;
            if Instant::now() >= until {
                return true;
            }
        }
        false
    }

    /// Ctrl+F: Pier's search bar over the grid. `here`: the keyboard is in the grid or in the line above.
    fn search(&mut self, ui: &mut egui::Ui, id: u64, here: bool) {
        use super::search;
        let ctx = ui.ctx().clone();
        let mut find = search::get(&ctx, id);
        // The search first: what is being written in a cell stays.
        if find.open && here && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            find.open = false;
        }
        let place = (self.at, self.cells.map_or((0, 0), |c| c.0));
        if let Ok(on) = self.sought.found.binary_search(&place) {
            find.current = on;
        }
        let (before, query) = (find.current, find.query.clone());
        search::set(&ctx, id, find);
        let mut room = ui.available_rect_before_wrap();
        room.min.y += LINE;
        let mut find = search::bar(ui, id, "Find in the file", false, room, |words| {
            self.seek(words);
            self.sought.found.len()
        });
        if !find.open {
            // One goes on from the cell found.
            self.focus |= std::mem::take(&mut self.finding) && self.cells.is_some();
            self.sought.jump = false;
            return;
        }
        self.finding = true;
        if find.query != query {
            // New words, or the same with a space more: `seek` knows.
            (find.jump, find.current) = (false, before);
        }
        // As many as the bar went through.
        let shown = self.sought.found.len().max(1);
        let more = self.look();
        if more {
            ctx.request_repaint();
        }
        let (found, count) = (&self.sought.found, self.sought.found.len());
        // From the selected cell, wherever one clicked since.
        let on = found.partition_point(|f| *f < place);
        let is_on = found.get(on) == Some(&place);
        let to = if find.jump && count > 0 {
            let is_next = find.current == (before.min(shown - 1) + 1) % shown;
            Some(if is_next { on + usize::from(is_on) } else { on + count - 1 } % count)
        } else if self.sought.jump && (on < count || !more) {
            self.sought.jump = false;
            (count > 0).then(|| on % count)
        } else {
            None
        };
        if let Some(to) = to {
            let (sheet, at) = found[to];
            if self.commit() {
                if sheet != self.at {
                    (self.at, self.reach) = (sheet, (0, 0));
                }
                (self.cells, self.go, find.current) = (Some((at, at)), Some(at), to);
                self.reached(at);
            } else {
                // A formula with a mistake is to be corrected first, but the words are typed to their end.
                self.focus = find.jump;
            }
            ctx.request_repaint();
        }
        find.jump = false;
        self.sought.current = find.current.min(count.saturating_sub(1));
        search::set(&ctx, id, find);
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
                let size = self.size();
                let at = if more { (end.0.min(size.0 - 1), end.1.min(size.1 - 1)) } else { from };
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
                self.leave();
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
                    if b.0 + 1 == sheet::ROWS || b.1 + 1 == sheet::COLUMNS {
                        self.copied = None; // whole rows or columns came or went
                    }
                    (self.at, self.cells, self.go) = (sheet, Some((a, b)), Some(a));
                }
                // The cells cut are back: pasted now, they are copied.
                let now = self.edit.now();
                self.copied.iter_mut().for_each(|c| c.cut = c.cut.filter(|cut| now >= *cut));
            }
            Act::All => {
                let (lines, columns) = self.most();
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

    /// Puts rows or columns in, takes some out, or gives them a width: what is being written first.
    fn shape(&mut self, change: impl FnOnce(&mut Edit) -> Result<(), String>) -> bool {
        if !self.commit() {
            return false;
        }
        self.said = change(&mut self.edit).err().unwrap_or_default();
        // As in Excel, the cells copied are forgotten: they may be elsewhere now.
        self.copied = None;
        self.said.is_empty()
    }

    /// The right-click menu: rows and columns put in beside those selected, or taken out.
    fn lines_menu(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let Some((a, b)) = self.selected().filter(|_| !self.is_away()) else { return };
        let mut asked = None;
        menu::context(ui, response, 230.0, |ui| {
            let both = self.asked == (true, true);
            for (on, axis, one, (from, to), (before, after)) in [
                (self.asked.0, Axis::Row, "row", (a.0, b.0), ("above", "below")),
                (self.asked.1, Axis::Column, "column", (a.1, b.1), ("before", "after")),
            ] {
                if !on {
                    continue;
                }
                if both && axis == Axis::Column {
                    menu::separator(ui);
                }
                let count = to + 1 - from;
                let lines = pier::text::count(count, one);
                for (words, at) in [(before, from), (after, to + 1)] {
                    if menu::Item::new(&format!("Insert {lines} {words}")).icon(icons::PLUS).show(ui).clicked() {
                        asked = Some((axis, at, count, true));
                    }
                }
                if menu::Item::new(&format!("Delete {lines}")).icon(icons::TRASH).danger().show(ui).clicked() {
                    asked = Some((axis, from, count, false));
                }
            }
            if asked.is_some() {
                ui.close();
            }
        });
        let Some((axis, at, count, is_in)) = asked else { return };
        let s = self.at;
        self.focus = true;
        if self.shape(|edit| if is_in { edit.insert(s, axis, at, count) } else { edit.remove(s, axis, at, count) }) && is_in {
            let (lines, columns) = self.most();
            let area = match axis {
                Axis::Row => ((at, 0), (at + count - 1, columns - 1)),
                Axis::Column => ((0, at), (lines - 1, at + count - 1)),
            };
            self.cells = Some(area);
        }
    }

    /// The column whose right edge is at `x` in the letters, `lefts`: where each starts.
    fn edge(lefts: &[f32], x: f32) -> Option<usize> {
        let c = lefts.partition_point(|left| *left < x - 4.0).checked_sub(1)?;
        (c + 1 < lefts.len() && (lefts[c + 1] - x).abs() <= 4.0).then_some(c)
    }

    /// The width that shows all of column `c`, in letters.
    fn fitted(&self, c: usize) -> f32 {
        let letters = |row: &Vec<sheet::Cell>| row.get(c).map_or(0, |cell| cell.text.lines().next().unwrap_or_default().chars().count());
        let most = self.edit.book.sheets[self.at].rows.iter().map(letters).max().unwrap_or(0);
        if most == 0 { 9.0 } else { (most as f32 + 2.0).clamp(4.0, 60.0) }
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
        // Its sheet too, when its formula was taken to another.
        let of = self.draft.as_ref().filter(|_| self.is_away()).map(|d| format!("{}!", quoted(&self.edit.book.sheets[d.sheet].name)));
        let name = format!("{}{}{}", of.unwrap_or_default(), sheet::column(at.1), at.0 + 1);
        ui.label(RichText::new(name).small().color(t.dim));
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

    /// `search`: the id of the file's search.
    pub fn show(&mut self, ui: &mut egui::Ui, path: &Path, search: u64) {
        // The field has the file's own name for its text: Ctrl+S is for the file whose field has the keyboard.
        let field = egui::Id::NULL.with(("file_editor", path));
        let bar = egui::Id::NULL.with(("file_bar", path));
        let focus = ui.memory(|m| m.focused());
        let here = focus == Some(field) || focus == Some(bar);
        self.search(ui, search, here);
        if let Some(draft) = self.draft.as_mut().filter(|_| here) {
            draft.in_bar = focus == Some(bar);
        }
        if here {
            self.keys(ui, field);
        } else {
            self.later.clear();
        }
        // Of one height, whatever is in it: the grid under it does not move.
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE), egui::Sense::hover());
        let line = egui::UiBuilder::new().max_rect(line).layout(egui::Layout::left_to_right(egui::Align::Center));
        self.bar(&mut ui.new_child(line), bar);
        self.grid(ui, path, [field, bar]);
        // Last: a field leaves the keyboard to what is clicked, here the cells around it.
        if std::mem::take(&mut self.focus) {
            let in_bar = self.draft.as_ref().is_some_and(|d| d.in_bar);
            ui.memory_mut(|m| m.request_focus(if in_bar { bar } else { field }));
            ui.ctx().request_repaint();
        }
        // Left for something else in Pier: as a click on another cell.
        let focus = ui.memory(|m| m.focused());
        if self.draft.is_some() && focus != Some(field) && focus != Some(bar) {
            self.commit();
            self.focus = false;
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, path: &Path, [field, bar]: [egui::Id; 2]) {
        let writer = if self.draft.as_ref().is_some_and(|d| d.in_bar) { bar } else { field };
        let mut left = false;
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
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(grid));
        let salt = ("sheet", path, self.at);
        let state = egui::scroll_area::State::load(ui.ctx(), inner.make_persistent_id(egui::IdSalt::new(salt)));
        // A page more than what is in sight. Not while the button is down: the scroll bar would run away from the pointer.
        let is_down = ui.input(|i| i.pointer.primary_down());
        let end = state.map_or(egui::Vec2::ZERO, |s| s.clamped_offset()) + grid.size() * if is_down { 1.0 } else { 2.0 };
        let fill = sheet.row((end.y / ROW).ceil().max(1.0) as usize - 1) + 1;
        self.fill.0 = if is_down { fill.max(self.fill.0) } else { fill };
        let lines = self.size().0;
        // Where each column starts.
        let mut lefts = vec![0.0f32];
        while lefts.len() <= sheet::COLUMNS
            && (lefts.len() <= scrolled.1 || lefts[lefts.len() - 1] < end.x || is_down && lefts.len() <= self.fill.1)
        {
            let c = lefts.len() - 1;
            let sized = self.sizing.filter(|s| s.0 == c).map(|s| s.1);
            let width = sized.unwrap_or_else(|| {
                sheet.widths.get(&c).map_or(9.0 * letter + 8.0, |w| if *w == 0.0 { 0.0 } else { (w * letter + 8.0).clamp(18.0, 480.0) })
            });
            lefts.push(lefts[c] + width);
        }
        self.fill.1 = lefts.len() - 1;
        let columns = self.size().1;
        let side = small.size * 0.62 * lines.to_string().len() as f32 + 16.0;
        let line = egui::Stroke::new(1.0, t.line);
        let area = egui::ScrollArea::both().id_salt(salt).auto_shrink(false);
        inner.spacing_mut().scroll.fade.strength = 0.0;
        let out = area.show_viewport(&mut inner, |ui, view| {
            // A line is a row that shows: those hidden take no room.
            let sheet = &self.edit.book.sheets[self.at];
            let count = sheet.line(lines);
            let size = vec2(side + lefts[columns], HEAD + count as f32 * ROW);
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
            // The other buttons leave the keyboard here.
            self.focus |= response.secondary_clicked() || response.middle_clicked();
            let at = |sheet: &sheet::Sheet, p: egui::Pos2| {
                let line = (((p.y - origin.y) / ROW).max(0.0) as usize).min(count.max(1) - 1);
                let r = sheet.row(line).min(lines - 1);
                (r, lefts.partition_point(|x| *x <= p.x - origin.x).saturating_sub(1).min(columns - 1))
            };
            // Between two letters: the edge of a column, to drag. Two clicks there fit it to what it holds.
            let on_heads = |p: egui::Pos2| p.y < clip.top() + HEAD && p.x > clip.left() + side;
            let edge = ui.input(|i| i.pointer.latest_pos()).filter(|p| response.contains_pointer() && on_heads(*p));
            let edge = edge.and_then(|p| Self::edge(&lefts, p.x - origin.x));
            if edge.is_some() || self.sizing.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let mut wide = None;
            if is_down && ui.input(|i| i.pointer.primary_pressed()) {
                self.sizing = edge.map(|c| (c, lefts[c + 1] - lefts[c]));
            }
            let was_sizing = self.sizing.is_some();
            self.focus |= was_sizing;
            if let Some((c, width)) = &mut self.sizing {
                let moved = ui.input(|i| i.pointer.total_drag_delta()).map_or(0.0, |d| d.x);
                let was = sheet.widths.get(c).map_or(9.0 * letter + 8.0, |w| (w * letter + 8.0).clamp(18.0, 480.0));
                if response.double_clicked() {
                    wide = Some((*c, None));
                } else if is_down && moved != 0.0 {
                    *width = (was + moved).clamp(18.0, 480.0);
                    ui.ctx().request_repaint();
                } else if !is_down && (*width - was).abs() > 0.5 {
                    wide = Some((*c, Some((*width - 8.0) / letter)));
                }
                if !is_down {
                    self.sizing = None;
                }
            }
            let clicked = response.interact_pointer_pos().filter(|_| response.secondary_clicked());
            if let Some(p) = clicked.filter(|_| !self.is_away() && self.commit()) {
                let (above, beside) = (p.y < clip.top() + HEAD, p.x < clip.left() + side);
                let (r, c) = at(&self.edit.book.sheets[self.at], p);
                // On those selected, it is for them all.
                let in_rows = self.selected().is_some_and(|(a, b)| (a.0..=b.0).contains(&r));
                let in_columns = self.selected().is_some_and(|(a, b)| (a.1..=b.1).contains(&c));
                let (last, first) = ((self.most().0 - 1, self.most().1 - 1), self.first());
                self.asked = (!above || beside, !beside || above);
                let whole_columns = self.selected().is_some_and(|(a, b)| a.0 <= first.0 && b.0 + 1 >= lines);
                let whole_rows = self.selected().is_some_and(|(a, b)| a.1 <= first.1 && b.1 + 1 >= columns);
                match (above, beside) {
                    (true, true) => self.cells = Some((first, last)),
                    (true, false) if !(in_columns && whole_columns) => self.cells = Some(((first.0, c), (last.0, c))),
                    (false, true) if !(in_rows && whole_rows) => self.cells = Some(((r, first.1), (r, last.1))),
                    (false, false) if !(in_rows && in_columns) => self.cells = Some(((r, c), (r, c))),
                    _ => {}
                }
            }
            if let Some(p) = response.interact_pointer_pos().filter(|_| (is_down || response.clicked()) && !was_sizing) {
                let (pressed, shift, start) = ui.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift, i.pointer.press_origin()));
                self.focus = true;
                let start = start.unwrap_or(p);
                let (above, beside) = (start.y < clip.top() + HEAD, start.x < clip.left() + side);
                let (r, c) = at(&self.edit.book.sheets[self.at], p);
                if pressed {
                    self.said.clear();
                    let is_pointing = self.slot(ui.ctx(), writer).is_some();
                    // Beside the field, in the cell being written: neither its own name nor another cell.
                    let own = self.cells.filter(|_| !above && !beside && !self.is_away()).map(|(at, _)| self.edit.whole(self.at, at));
                    let is_own = own == Some(self.edit.whole(self.at, (r, c)));
                    self.draft.iter_mut().for_each(|d| d.from = (is_pointing && !is_own).then_some((r, c)));
                    if !is_pointing && self.is_away() {
                        // Its own sheet comes back once this one is drawn.
                        left = true;
                    } else if !is_pointing {
                        self.commit();
                    }
                }
                if let Some(from) = self.draft.as_ref().and_then(|d| d.from) {
                    self.point(ui.ctx(), writer, (from, (r, c)), (above, beside));
                } else if self.draft.is_none() {
                    let most = self.most();
                    let far = (if above { most.0 - 1 } else { r }, if beside { most.1 - 1 } else { c });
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
            if let Some((c, width)) = wide {
                // With the other columns selected whole, when it is one of them.
                let whole = self.selected().filter(|(a, b)| a.0 <= self.first().0 && b.0 + 1 >= lines && (a.1..=b.1).contains(&c));
                let (s, columns) = (self.at, whole.map_or(c..c + 1, |(a, b)| a.1..b.1 + 1));
                let width = width.unwrap_or_else(|| self.fitted(c));
                self.shape(|edit| edit.widen(s, columns, width));
            }
            self.lines_menu(ui, &response);
            // What the last change asks for: first what shows.
            let shown = columns_shown.first().map_or(0..0, |first| *first..columns_shown.last().unwrap_or(first) + 1);
            let sight = rows.first().map_or(0..0, |first| *first..rows.last().unwrap_or(first) + 1);
            let is_left = self.edit.work(Some((self.at, sight.clone(), shown.clone())), Instant::now() + WORK);
            self.worked = (!is_left).then(|| self.edit.now());
            if is_left {
                ui.ctx().request_repaint();
            }
            let book = &self.edit.book;
            let sheet = &book.sheets[self.at];
            let away = self.is_away();
            let selected = self.selected().filter(|_| !away);
            let place = |r: usize, c: usize| {
                let (c, y) = (c.min(columns - 1), |r: usize| sheet.line(r) as f32 * ROW);
                egui::Rect::from_min_max(origin + vec2(lefts[c], y(r)), origin + vec2(lefts[c + 1], y(r + 1)))
            };
            let whole = |at: Place| {
                let (a, b) = self.edit.whole(self.at, at);
                place(a.0, a.1).union(place(b.0, b.1))
            };
            let active = self.cells.filter(|_| !away).map(|(at, _)| whole(at));
            if let Some(mut to) = self.go.take().map(whole) {
                // Not under the letters and the numbers, nor the search.
                to.min -= vec2(side, HEAD + if self.finding { 48.0 } else { 0.0 });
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
            let found = if self.finding { self.sought.found.as_slice() } else { &[] };
            for &r in &rows {
                let first = found.partition_point(|f| *f < (self.at, (r, shown.start)));
                let here = found.iter().enumerate().skip(first).take_while(|(_, f)| **f < (self.at, (r, shown.end)));
                for (i, (_, at)) in here {
                    painter.rect_filled(whole(*at), 0, t.yellow.gamma_multiply(0.35));
                    if i == self.sought.current {
                        painter.rect_stroke(whole(*at), 0, egui::Stroke::new(2.0, t.yellow), egui::StrokeKind::Outside);
                    }
                }
            }
            // What the formula being written reads here.
            if self.draft.is_some() && self.text.starts_with('=') {
                let line = egui::Stroke::new(1.0, t.accent.gamma_multiply(0.6));
                for (_, _, (a, b)) in reads(&self.text).into_iter().filter(|r| self.is_in_sight(r.1.as_deref())) {
                    painter.rect_stroke(whole(a).union(whole(b)), 0, line, egui::StrokeKind::Inside);
                }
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
        if left {
            self.commit();
        }
        if tabs > 0.0 {
            let place = egui::Rect::from_min_max(pos2(room.left(), room.bottom() - tabs + 6.0), room.max);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
            egui::ScrollArea::horizontal().id_salt(("sheets", path)).show(&mut ui, |ui| {
                let names: Vec<(usize, &str)> = self.edit.book.sheets.iter().enumerate().map(|(i, s)| (i, s.name.as_str())).collect();
                let mut at = self.at;
                style::segmented(ui, &mut at, &names);
                if at == self.at {
                    return;
                }
                // To point at its cells: the line above goes on with the formula.
                if let Some(slot) = self.slot(ui.ctx(), writer) {
                    end_of(ui.ctx(), bar, &self.text[..slot.end]);
                    self.draft.iter_mut().for_each(|d| d.in_bar = true);
                    (self.at, self.reach, self.focus) = (at, (0, 0), true);
                } else if self.commit() {
                    (self.at, self.cells, self.reach, self.go) = (at, None, (0, 0), None);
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
            .event_filter(egui::EventFilter { escape: writing || self.finding, ..FILTER })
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

/// Whether the name of a cell can go between these two parts of what is written: in a formula, after a sign, out of
/// quotes and brackets.
fn takes_name(before: &str, after: &str) -> bool {
    let (mut quote, mut open) = (None, 0);
    for c in before.chars() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '[' | '{') => open += 1,
            (None, ']' | '}') => open -= 1,
            _ => {}
        }
    }
    before.starts_with('=')
        && quote.is_none()
        && open == 0
        && before.trim_end().ends_with(|c| "=+-*/^&<>(;,:".contains(c))
        && !after.starts_with(|c: char| c.is_alphanumeric() || "$_.\"'([{".contains(c))
}

/// The cells a formula reads, as it is being written: where in it (in bytes), the sheet it says, and which ones.
fn reads(formula: &str) -> Vec<(Range<usize>, Option<String>, Area)> {
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '$' | '_' | '.' | '\\');
    let word = |rest: &str| rest.find(|c| !is_word(c)).unwrap_or(rest.len());
    let is_name = |rest: &str| !rest.starts_with(['(', '[', '!']);
    // `B2`, `B` or `2`; whole columns and rows only go by two.
    let cell = |name: &str| sheet::place(name).map(|at| (at, at));
    let column = |name: &str| {
        let at = sheet::place(&format!("{name}1")).filter(|_| !name.contains(|c: char| c.is_ascii_digit()))?;
        Some(((0, at.1), (sheet::ROWS - 1, at.1)))
    };
    let row = |name: &str| sheet::place(&format!("A{name}")).map(|(r, _)| ((r, 0), (r, sheet::COLUMNS - 1)));
    let (mut out, mut at) = (vec![], 0);
    // The sheet said before a cell, and where.
    let mut named: Option<(usize, String)> = None;
    while let Some(c) = formula[at..].chars().next() {
        let (start, rest) = (at, &formula[at..]);
        at += match c {
            '"' | '\'' => {
                // Twice, it is one of its letters.
                let mut end = 1;
                while let Some(i) = rest[end..].find(c) {
                    end += i + 1;
                    if !rest[end..].starts_with(c) {
                        break;
                    }
                    end += 1;
                }
                if end == 1 { rest.len() } else { end }
            }
            // The columns of a table, or another file.
            '[' => rest.find(']').map_or(rest.len(), |i| i + 1),
            c if is_word(c) => word(rest),
            c => c.len_utf8(),
        };
        // Of several sheets, or of another file.
        let is_far = formula[..start].ends_with([']', ':']);
        if c != '"' && formula[at..].starts_with('!') {
            let name = formula[start..at].trim_matches('\'').replace("''", "'");
            named = Some((start, if is_far { "[".into() } else { name }));
            at += 1;
            continue;
        }
        let (first, before) = (&formula[start..at], named.take());
        if !is_word(c) || is_far && before.is_none() || !is_name(&formula[at..]) {
            continue;
        }
        let last = formula[at..].strip_prefix(':').map(|rest| &rest[..word(rest)]);
        let last = last.filter(|last| is_name(&formula[at + 1 + last.len()..]));
        let both = |of: &dyn Fn(&str) -> Option<Area>| Some((of(first)?, of(last?)?));
        let area = match both(&cell).or_else(|| both(&column)).or_else(|| both(&row)) {
            Some((a, b)) => {
                at += 1 + last.map_or(0, str::len);
                Some(((a.0.0.min(b.0.0), a.0.1.min(b.0.1)), (a.1.0.max(b.1.0), a.1.1.max(b.1.1))))
            }
            None => cell(first),
        };
        if let Some(area) = area {
            let (start, sheet) = before.map_or((start, None), |(at, sheet)| (at, Some(sheet)));
            out.push((start..at, sheet, area));
        }
    }
    out
}

/// The name of a sheet as a formula says it: between quotes when it could be read as something else.
fn quoted(name: &str) -> String {
    let upper = name.to_uppercase();
    let is_plain = name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit());
    // `R1C1` is a cell too, for Excel.
    let is_other = ["R", "C", "RC", "TRUE", "FALSE", "VRAI", "FAUX"].contains(&upper.replace(|c: char| c.is_ascii_digit(), "").as_str());
    if is_plain && !is_other && sheet::place(name).is_none() { name.to_owned() } else { format!("'{}'", name.replace('\'', "''")) }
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
    /// The id of the file's search.
    const SEARCH: u64 = 7;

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
            let t = style::theme(ui);
            let mut grid = ui.available_rect_before_wrap();
            grid.min.y += LINE + ui.spacing().item_spacing.y;
            ui.data_mut(|d| {
                d.insert_temp(egui::Id::NULL.with("test grid"), grid);
                d.insert_temp(egui::Id::NULL.with("test colors"), (t.accent.gamma_multiply(0.6), t.yellow.gamma_multiply(0.35)));
            });
            view.show(ui, Path::new(PATH), SEARCH);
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
        // Past the right and the bottom edges.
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
    fn one_scrolls_on_past_the_last_cells() {
        let mut h = harness(view(&file(TEAS)));
        let first = h.state().size();
        let wheel = |h: &mut Harness<'_, View>, delta: egui::Vec2| {
            h.hover_at(pos2(400.0, 300.0));
            for _ in 0..30 {
                h.event(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                });
                h.run_steps(4);
            }
        };
        wheel(&mut h, vec2(-200.0, -200.0));
        let far = h.state().size();
        assert!(far.0 > first.0 + 200 && far.1 > first.1 + 40, "{first:?} {far:?}");
        // The button down, the end stays where it is: the scroll bar does not run away.
        h.drag_at(pos2(400.0, 300.0));
        h.run_steps(5);
        assert_eq!(h.state().size(), far);
        h.drop_at(pos2(400.0, 300.0));
        h.run_steps(3);
        // A column selected whole stays so, and back at the start the grid is small again.
        h.state_mut().cells = Some(((0, 1), (sheet::ROWS - 1, 1)));
        h.state_mut().reach = (0, 0);
        wheel(&mut h, vec2(200.0, 200.0));
        let near = h.state().size();
        assert!(near.0 <= first.0.max(far.0 / 2) && h.state().selected() == Some(((0, 1), (near.0 - 1, 1))), "{near:?}");
        press(&mut h, Modifiers::SHIFT, Key::ArrowRight);
        assert!(h.state().size().0 < 2 * first.0 + 5, "not up to Excel's last row");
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
        // The wheel's button selects nothing, and the keyboard stays.
        let at = h.get_by_label_contains("4").rect().left_bottom() + vec2(60.0, 120.0);
        h.hover_at(at);
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Middle, pressed, modifiers: Modifiers::NONE });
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
        // With a formula taken to the other sheet, and a search open: it goes on, and moves to no cell by itself.
        let mut old = view(&file(TEAS));
        old.cells = Some(((1, 1), (1, 1)));
        old.begin(None);
        (old.at, old.finding) = (1, true);
        old.seek("mint");
        let mut new = view(&file(TEAS)).after(old);
        assert_eq!((new.at, new.cells, new.finding), (0, Some(((1, 1), (1, 1))), true));
        new.seek("Mint ");
        assert!(!new.sought.jump);
        new.worked = Some(0);
        assert!(!new.look() && new.sought.found == [(0, (1, 0))]);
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
        assert_eq!(h.state().cells, Some(((0, 0), (sheet::ROWS - 1, 0))));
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

    /// The middle of a cell in the window; -1: the heads. The columns have no width of their own here.
    fn spot(h: &Harness<'_, View>, r: isize, c: isize) -> egui::Pos2 {
        let size = |style: egui::TextStyle| style.resolve(&h.ctx.global_style()).size;
        let wide = 9.0 * (size(egui::TextStyle::Body) - 0.5) * 0.56 + 8.0;
        let digits = h.state().size().0.to_string().len() as f32;
        let side = size(egui::TextStyle::Small) * 0.62 * digits + 16.0;
        let x = if c < 0 { side / 2.0 } else { side + (c as f32 + 0.5) * wide };
        let grid: egui::Rect = h.ctx.data(|d| d.get_temp(egui::Id::NULL.with("test grid"))).unwrap();
        grid.min + vec2(x, (r + 1) as f32 * ROW + ROW / 2.0)
    }

    fn drag(h: &mut Harness<'_, View>, from: (isize, isize), to: (isize, isize)) {
        let (from, to) = (spot(h, from.0, from.1), spot(h, to.0, to.1));
        let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.hover_at(from);
        h.step();
        h.event(button(from, true));
        h.step();
        if from != to {
            h.hover_at(to);
            h.step();
        }
        h.event(button(to, false));
        h.run_steps(3);
    }

    fn point(h: &mut Harness<'_, View>, r: isize, c: isize) {
        drag(h, (r, c), (r, c));
    }

    /// `TEAS`, with columns as wide as those of an empty sheet.
    fn teas(name: &str) -> Harness<'static, View> {
        let mut view = view(&file(&TEAS.replace("## All", &format!("## {name}"))));
        view.edit.book.sheets.iter_mut().for_each(|s| s.widths.clear());
        harness(view)
    }

    #[test]
    fn a_formula_takes_the_name_of_the_cells_one_points_at() {
        let mut h = teas("All");
        click(&mut h, 4, 1);
        point(&mut h, 4, 1);
        assert_eq!(h.state().cells, Some(((4, 1), (4, 1))), "the places of the test are the grid's");
        write(&mut h, "=");
        let steps = [
            ("", (1, 1), (1, 1), "=B2"),
            // Another right after takes its place; the name of a range is written from its first cell.
            ("", (2, 1), (2, 1), "=B3"),
            ("+SUM(", (2, 2), (1, 1), "=B3+SUM(B2:C3"),
            (";", (-1, 1), (-1, 1), "=B3+SUM(B2:C3;B:B"),
            ("", (2, -1), (1, -1), "=B3+SUM(B2:C3;2:3"),
            (";B2:", (2, 2), (2, 2), "=B3+SUM(B2:C3;2:3;B2:C3"),
            (")*", (1, 1), (1, 1), "=B3+SUM(B2:C3;2:3;B2:C3)*B2"),
        ];
        for (typed, from, to, now) in steps {
            if !typed.is_empty() {
                write(&mut h, typed);
            }
            drag(&mut h, from, to);
            assert_eq!(h.state().text, now);
            assert!(h.state().draft.is_some() && h.state().cells == Some(((4, 1), (4, 1))));
        }
        // Undone, what was typed is there again; a name typed over is not replaced.
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.state().draft.is_none() && text(&h, 4, 1).is_empty());
        write(&mut h, "=B2*C2");
        // After a cell, no name can go: it is entered, and the click selects.
        point(&mut h, 2, 0);
        assert_eq!((text(&h, 4, 1), h.state().cells), ("18".into(), Some(((2, 0), (2, 0)))));
        // In the middle, where its cursor is.
        point(&mut h, 4, 1);
        press(&mut h, Modifiers::NONE, Key::F2);
        for _ in 0..2 {
            press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        }
        press(&mut h, Modifiers::SHIFT, Key::ArrowRight);
        press(&mut h, Modifiers::SHIFT, Key::ArrowRight);
        point(&mut h, 2, 2);
        assert_eq!(h.state().text, "=B2*C3");
        // Merged cells: the first one.
        h.state_mut().edit.book.sheets[0].merges.push(((1, 1), (2, 2)));
        point(&mut h, 2, 2);
        assert_eq!(h.state().text, "=B2*B2");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((text(&h, 4, 1), h.state().cells), ("9".into(), Some(((5, 1), (5, 1)))));
    }

    #[test]
    fn a_formula_goes_on_in_another_sheet() {
        for (name, said, typed) in [("All", "=B2+All!A2", "*2"), ("It's all", "=B2+'It''s all'!A2", ""), ("AB12", "=B2+'AB12'!A2", "")] {
            let mut h = teas(name);
            click(&mut h, 4, 1);
            write(&mut h, "=B2+");
            h.get_by_label(name).click();
            h.run_steps(4);
            assert!(h.state().at == 1 && h.state().text == "=B2+" && h.state().draft.is_some());
            point(&mut h, 1, 0);
            assert_eq!(h.state().text, said);
            // The keyboard is in the formula still.
            if !typed.is_empty() {
                write(&mut h, typed);
            }
            press(&mut h, Modifiers::NONE, Key::Enter);
            let sum = if typed.is_empty() { "17" } else { "31" };
            assert_eq!((h.state().at, text(&h, 4, 1), h.state().cells), (0, sum.into(), Some(((5, 1), (5, 1)))));
            assert_eq!(h.state().edit.said(0, (4, 1)), format!("{said}{typed}"));
            write(&mut h, "x");
            assert_eq!(h.state().text, "x", "the grid has the keyboard again");
        }
        let mut h = teas("All");
        click(&mut h, 4, 1);
        write(&mut h, "=SUM(");
        h.get_by_label("All").click();
        h.run_steps(4);
        drag(&mut h, (0, 0), (1, 0));
        write(&mut h, ":");
        point(&mut h, 2, 0);
        assert_eq!(h.state().text, "=SUM(All!A1:A2:A3");
        // Back on its own sheet: the other end of that range is not here. Then left as it was.
        h.get_by_label("Teas").click();
        h.run_steps(4);
        point(&mut h, 1, 0);
        assert_eq!((h.state().at, h.state().text.as_str()), (0, "=SUM(All!A1:A2:A3"));
        assert!(h.state().said.contains("not complete"));
        press(&mut h, Modifiers::NONE, Key::Escape);
        write(&mut h, "=");
        h.get_by_label("All").click();
        h.run_steps(4);
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.state().at == 0 && h.state().draft.is_none() && text(&h, 4, 1).is_empty());
        // Where no name can go, a click enters it: its own sheet comes back.
        write(&mut h, "=");
        h.get_by_label("All").click();
        h.run_steps(4);
        point(&mut h, 1, 0);
        write(&mut h, "+1");
        point(&mut h, 0, 0);
        assert_eq!((h.state().at, text(&h, 4, 1), h.state().draft.is_none()), (0, "15".into(), true));
    }

    #[test]
    fn the_line_above_takes_names_too() {
        let mut h = teas("All");
        click(&mut h, 4, 1);
        write(&mut h, "=B2");
        let line = h.get_by_label("=B2").rect();
        let button = |pressed| Event::PointerButton {
            pos: line.right_center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.hover_at(line.right_center());
        h.step();
        for pressed in [true, false] {
            h.event(button(pressed));
            h.step();
        }
        h.run_steps(2);
        write(&mut h, "+");
        point(&mut h, 2, 1);
        assert_eq!(h.state().text, "=B2+B3");
        let bar = egui::Id::NULL.with(("file_bar", Path::new(PATH)));
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(bar));
        write(&mut h, "+1");
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(text(&h, 4, 1), "8");
    }

    #[test]
    fn a_name_goes_after_a_sign_and_what_is_read_is_known() {
        for yes in ["=", "= ", "=A1+", "=SUM(", "=IF(A1>", "=SUM(A1;", "=SUM(A1, ", "=\"a\"&", "='It''s'!B2:"] {
            assert!(takes_name(yes, "") && takes_name(yes, ")"), "{yes}");
        }
        for (before, after) in
            [("", ""), ("a", ""), ("1+", ""), ("=A1", ""), ("=SUM(A1)", ""), ("=\"a+", "\""), ("=", "B2"), ("=T[a,", "]")]
        {
            assert!(!takes_name(before, after), "{before}|{after}");
        }
        let read = |text: &str| -> Vec<String> {
            let name = |(r, c): Place| format!("{}{}", sheet::column(c), r + 1);
            let one = |(at, sheet, (a, b)): (Range<usize>, Option<String>, Area)| {
                format!("{} {} {}:{}", &text[at], sheet.unwrap_or_default(), name(a), name(b))
            };
            reads(text).into_iter().map(one).collect()
        };
        assert_eq!(read("=$B$2+LOG10(C3:B1)*\"D4\"+D"), ["$B$2  B2:B2", "C3:B1  B1:C3"]);
        assert_eq!(read("=SUM(B:C;2:3)+4"), ["B:C  B1:C1048576", "2:3  A2:XFD3"]);
        assert_eq!(
            read("='It''s'!B2+Teas!A1:B2+[1]Data!C3+T[B2]+Jan:Data!B2"),
            ["'It''s'!B2 It's B2:B2", "Teas!A1:B2 Teas A1:B2", "Data!C3 [ C3:C3", "Data!B2 [ B2:B2"]
        );
        assert!(read("=\"B2").is_empty() && read("='B2").is_empty() && read("=[B2").is_empty());
        assert_eq!(
            ["Teas", "Été_2", "My sheet", "2026", "B2", "r1c1", "Vrai", "It's"].map(quoted),
            ["Teas", "Été_2", "'My sheet'", "'2026'", "'B2'", "'r1c1'", "'Vrai'", "'It''s'"]
        );
    }

    /// How many cells have the outline of what a formula reads, and the tint of what is found.
    fn painted(h: &Harness<'_, View>) -> (usize, usize) {
        let (outline, tint): (Color32, Color32) = h.ctx.data(|d| d.get_temp(egui::Id::NULL.with("test colors"))).unwrap();
        (painted_in(h, outline), painted_in(h, tint))
    }

    fn painted_in(h: &Harness<'_, View>, color: Color32) -> usize {
        let is_so =
            |s: &&egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == color || r.stroke.color == color);
        h.output().shapes.iter().filter(is_so).count()
    }

    #[test]
    fn what_a_formula_reads_in_sight_has_an_outline() {
        let mut h = teas("All");
        click(&mut h, 4, 1);
        write(&mut h, "=B2+SUM(C2:C3)+All!A2+teas!A1");
        assert_eq!(painted(&h).0, 3);
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(painted(&h).0, 0);
    }

    #[test]
    fn ctrl_f_goes_through_all_the_sheets() {
        let bytes =
            file("## Teas\n|Tea|Price|Sum|\n|-|-|-|\n|Mint|3|=B2*2|\n|mint tea|4|=B3*2|\n## All\n|Mint|\n|-|\n|=SUM(Teas!C2:C3)|\n");
        let mut h = harness(view(&bytes));
        let find = |h: &mut Harness<'_, View>, words: &str| {
            press(h, Modifiers::COMMAND, Key::F);
            h.run_steps(2);
            press(h, Modifiers::COMMAND, Key::A);
            write(h, words);
            h.run_steps(4);
        };
        // With no cell selected, whatever the case.
        find(&mut h, "MINT");
        assert!(h.query_by_label("1 / 3").is_some());
        assert_eq!((h.state().at, h.state().cells, painted(&h).1), (0, Some(((1, 0), (1, 0))), 2));
        press(&mut h, Modifiers::NONE, Key::Enter);
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert!(h.query_by_label("3 / 3").is_some());
        assert_eq!((h.state().at, h.state().cells, painted(&h).1), (1, Some(((0, 0), (0, 0))), 1));
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!((h.state().at, h.state().cells), (0, Some(((1, 0), (1, 0)))));
        press(&mut h, Modifiers::SHIFT, Key::Enter);
        assert_eq!(h.state().at, 1);
        // Escape: the grid has the keyboard, on the cell found.
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.query_by_label("3 / 3").is_none() && painted(&h).1 == 0);
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        assert_eq!(h.state().cells, Some(((1, 0), (1, 0))));
        // From the selected cell, in the formulas; from the grid's own field.
        click(&mut h, 1, 0);
        find(&mut h, "=sum(");
        assert!(h.query_by_label("1 / 1").is_some());
        press(&mut h, Modifiers::NONE, Key::Escape);
        find(&mut h, "nothing");
        assert!(h.query_by_label("none").is_some() && h.state().cells == Some(((1, 0), (1, 0))));
        press(&mut h, Modifiers::NONE, Key::Escape);
        // Typed in a cell meanwhile: found after the change, and what is being written stays.
        find(&mut h, "14");
        assert!(h.query_by_label("1 / 1").is_some());
        h.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("file_editor", Path::new(PATH)))));
        h.run_steps(2);
        write(&mut h, "=7*");
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.query_by_label("1 / 1").is_none() && h.state().draft.is_some() && h.state().text == "=7*");
        write(&mut h, "2");
        press(&mut h, Modifiers::NONE, Key::Enter);
        press(&mut h, Modifiers::COMMAND, Key::F);
        h.run_steps(4);
        assert!(h.query_by_label("1 / 1").is_some());
    }

    #[test]
    fn a_search_begins_at_the_selected_cell_and_leaves_what_is_hidden() {
        let mut view = view(&file("|Tea|Note|\n|-|-|\n|Mint|a|\n|Mint|mint|\n|Black|mint|\n"));
        view.edit.book.sheets[0].widths.insert(1, 0.0);
        let mut h = harness(view);
        click(&mut h, 2, 0);
        // A cell with a mistake is not left, and one types the words to their end.
        write(&mut h, "=mint(");
        press(&mut h, Modifiers::COMMAND, Key::F);
        h.run_steps(2);
        write(&mut h, "mi");
        write(&mut h, "nt");
        assert!(super::super::search::get(&h.ctx, SEARCH).query == "mint" && h.state().text == "=mint(");
        assert!(h.query_by_label("2 / 2").is_some(), "column B is hidden");
        press(&mut h, Modifiers::NONE, Key::Enter);
        press(&mut h, Modifiers::NONE, Key::Escape);
        press(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.state().draft.is_none());
        press(&mut h, Modifiers::COMMAND, Key::F);
        h.run_steps(2);
        press(&mut h, Modifiers::COMMAND, Key::A);
        write(&mut h, "Mint");
        write(&mut h, "x");
        press(&mut h, Modifiers::NONE, Key::Backspace);
        h.run_steps(2);
        assert_eq!(h.state().cells, Some(((2, 0), (2, 0))));
        assert!(h.query_by_label("2 / 2").is_some());
    }

    /// Its cells are looked in a part at a time: a frame gives them `WORK`.
    #[test]
    fn a_big_book_is_searched_over_several_frames() {
        let rows: String = (0..20_000).map(|i| format!("|Name {i}|{i}|{}.5|a note of some words|=B{}*2|\n", i * 3, i + 2)).collect();
        let mut view = view(&file(&format!("|Name|Count|Price|Note|Double|\n|-|-|-|-|-|\n{rows}")));
        view.worked = Some(0);
        view.seek("words");
        let (mut parts, mut longest) = (0, Duration::ZERO);
        loop {
            let start = Instant::now();
            let more = view.look();
            longest = longest.max(start.elapsed());
            parts += 1;
            if !more {
                break;
            }
        }
        println!("{parts} parts, the longest {longest:?}");
        assert_eq!(view.sought.found.len(), 20_000);
        assert!(parts > 1 && !view.look());
    }

    /// A file in Pier's window, once it is read.
    fn in_pier(path: &Path) -> (Harness<'static>, std::rc::Rc<std::cell::RefCell<super::super::PierApp>>) {
        use super::super::files_view::FilePage;
        let (mut h, app) = super::super::preview::harness_app(
            Harness::builder(),
            1.0,
            vec2(1200.0, 800.0),
            true,
            |_| {},
            |app| {
                app.ws.tabs = vec![pier::workspace::Tab::offline("C:/work/blog")];
            },
        );
        // Opened in a window already drawn: its buttons are where they stay from the first frame that has them.
        app.borrow_mut().files.push(FilePage::open(path.to_owned(), path.parent().unwrap().to_owned(), None));
        app.borrow_mut().show_file(0);
        for _ in 0..200 {
            h.run_steps(1);
            if h.query_by_label("Find in the file (Ctrl+F)").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        (h, app)
    }

    #[test]
    fn the_search_of_a_file_is_closed_before_the_file() {
        let dir = std::env::temp_dir().join(format!("pier-find-in-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.md"), "## Teas\n\nMint first\n\n## Second\n\nMint, and mint again\n").unwrap();
        document::make(&dir.join("a.md"), &dir.join("talk.pptx")).unwrap();
        std::fs::write(dir.join("teas.xlsx"), file(TEAS)).unwrap();
        for (name, count) in [("teas.xlsx", "1 / 1"), ("talk.pptx", "1 / 3")] {
            let (mut h, app) = in_pier(&dir.join(name));
            let press = |h: &mut Harness<'_>, modifiers, key| {
                h.key_press_modifiers(modifiers, key);
                h.run_steps(4);
            };
            h.get_by_label("Find in the file (Ctrl+F)").click();
            h.run_steps(4);
            h.event(Event::Text("mint".into()));
            // A few milliseconds of search a frame: more frames on a busy computer.
            for _ in 0..1000 {
                h.run_steps(1);
                if h.query_by_label(count).is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(h.query_by_label(count).is_some(), "{name}");
            press(&mut h, Modifiers::NONE, Key::Escape);
            assert!(h.query_by_label(count).is_none() && app.borrow().file_shown.is_some(), "{name}");
            // With the keyboard nowhere.
            press(&mut h, Modifiers::COMMAND, Key::F);
            assert!(h.query_by_label(count).is_some(), "{name}: by its keys");
            let focus = h.ctx.memory(|m| m.focused()).unwrap();
            h.ctx.memory_mut(|m| m.surrender_focus(focus));
            h.run_steps(2);
            press(&mut h, Modifiers::NONE, Key::Escape);
            assert!(h.query_by_label(count).is_none() && app.borrow().file_shown.is_some(), "{name}");
            // The grid had it back: it is left, then the file.
            press(&mut h, Modifiers::NONE, Key::Escape);
            press(&mut h, Modifiers::NONE, Key::Escape);
            assert!(app.borrow().file_shown.is_none(), "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rows_and_columns_are_put_in_taken_out_and_made_wider() {
        // The grid starts under the line above it: the letters, then the rows; the numbers beside.
        let mut h = harness(view(&file("```csv\na,1,=B1*2\nb,2,=B2*2\nc,3,=SUM(B1:B3)\n```\n")));
        let grid: egui::Rect = h.ctx.data(|d| d.get_temp(egui::Id::NULL.with("test grid"))).unwrap();
        let width = |h: &Harness<'_, View>, c: usize| h.state().edit.book.sheets[0].widths.get(&c).copied().unwrap_or(9.0);
        let choose = |h: &mut Harness<'_, View>, at: egui::Pos2, what: &str| {
            super::super::behaviour::click_with(h, at, egui::PointerButton::Secondary);
            h.run_steps(3);
            h.get_by_label(what).click();
            h.run_steps(4);
        };
        let row = |r: f32| grid.min + vec2(8.0, HEAD + (r + 0.5) * ROW);
        choose(&mut h, row(1.0), "Insert 1 row above");
        assert_eq!((text(&h, 1, 0), text(&h, 2, 0)), (String::new(), "b".into()));
        assert_eq!(h.state().edit.said(0, (3, 2)), "=SUM(B1:B4)", "formulas follow");
        // Several rows selected, on one of them.
        h.state_mut().cells = Some(((1, 0), (2, sheet::COLUMNS - 1)));
        h.run_steps(2);
        choose(&mut h, row(2.0), "Delete 2 rows");
        assert_eq!((text(&h, 0, 0), text(&h, 1, 0)), ("a".into(), "c".into()));
        for _ in 0..2 {
            press(&mut h, Modifiers::COMMAND, Key::Z);
        }
        assert_eq!((text(&h, 1, 0), h.state().edit.dirty()), ("b".into(), false));
        // On a cell: both rows and columns.
        click(&mut h, 0, 1);
        super::super::behaviour::click_with(&mut h, row(0.0) + vec2(60.0, 0.0), egui::PointerButton::Secondary);
        h.run_steps(3);
        assert!(h.query_by_label("Insert 1 row below").is_some() && h.query_by_label("Delete 1 column").is_some());
        press(&mut h, Modifiers::NONE, Key::Escape);

        // The edge of the first column, dragged; then two clicks.
        let font = h.ctx.global_style().text_styles[&egui::TextStyle::Body].size - 0.5;
        let letter = font.max(9.0) * 0.56;
        let small = h.ctx.global_style().text_styles[&egui::TextStyle::Small].size;
        let side = small * 0.62 * h.state().size().0.to_string().len() as f32 + 16.0;
        let (was, next) = (width(&h, 0), width(&h, 1));
        let edge = grid.min + vec2(side + was * letter + 8.0, HEAD / 2.0);
        h.hover_at(edge);
        h.run_steps(2);
        h.drag_at(edge);
        h.run_steps(2);
        h.hover_at(edge + vec2(10.0 * letter, 0.0));
        h.run_steps(2);
        h.drop_at(edge + vec2(10.0 * letter, 0.0));
        h.run_steps(3);
        assert!((width(&h, 0) - was - 10.0).abs() < 0.2, "{}", width(&h, 0));
        assert_eq!(width(&h, 1), next);
        let edge = edge + vec2(10.0 * letter, 0.0);
        for _ in 0..2 {
            super::super::behaviour::click_at(&mut h, edge);
        }
        h.run_steps(3);
        assert_eq!(width(&h, 0), 4.0, "as wide as what it holds, no less than 4 letters");
        press(&mut h, Modifiers::COMMAND, Key::Z);
        assert!((width(&h, 0) - was - 10.0).abs() < 0.2);
    }

    #[test]
    fn ctrl_s_writes_every_sheet_in_the_file() {
        let dir = std::env::temp_dir().join(format!("pier-sheets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("teas.xlsx");
        std::fs::write(&path, file(TEAS)).unwrap();
        let (mut h, _app) = in_pier(&path);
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
