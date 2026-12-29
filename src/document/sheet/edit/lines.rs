//! Rows and columns put in, taken out or made wider: in the book, and in every part of the file that names cells.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    Column,
}

const AXES: [Axis; 2] = [Axis::Row, Axis::Column];
/// The width of a column that has none of its own, in letters, its margins included.
const USUAL: f32 = 9.140625;

impl Axis {
    /// How many of them a sheet has.
    pub(super) fn count(self) -> usize {
        if self == Axis::Row { ROWS } else { COLUMNS }
    }

    fn of(self, at: Place) -> usize {
        if self == Axis::Row { at.0 } else { at.1 }
    }
}

/// Of a row or column, how many; or which columns, and their width.
#[derive(Clone, Debug)]
pub(super) enum Change {
    In(Axis, usize, usize),
    Out(Axis, usize, usize),
    Wide(Range<usize>, f32),
}

impl Default for Change {
    fn default() -> Self {
        Change::Wide(0..0, 0.0)
    }
}

impl Change {
    pub(super) fn is_nothing(&self) -> bool {
        match self {
            Change::In(_, _, count) | Change::Out(_, _, count) => *count == 0,
            Change::Wide(columns, _) => columns.is_empty(),
        }
    }

    pub(super) fn moves(&self) -> bool {
        !matches!(self, Change::Wide(..))
    }

    fn is_on(&self, axis: Axis) -> bool {
        match self {
            Change::In(on, ..) | Change::Out(on, ..) => *on == axis,
            Change::Wide(..) => axis == Axis::Column,
        }
    }

    /// The cells it is about.
    pub(super) fn area(&self) -> Area {
        match *self {
            Change::In(Axis::Row, at, count) | Change::Out(Axis::Row, at, count) => ((at, 0), (at + count - 1, COLUMNS - 1)),
            Change::In(_, at, count) | Change::Out(_, at, count) => ((0, at), (ROWS - 1, at + count - 1)),
            Change::Wide(ref columns, _) => ((0, columns.start), (ROWS - 1, columns.end - 1)),
        }
    }

    pub(super) fn landed(&self, s: usize, at: At) -> Option<At> {
        if at.0 == s { landed(std::slice::from_ref(self), (at.1, at.2)).map(|(r, c)| (s, r, c)) } else { Some(at) }
    }
}

/// Where the rows (or columns) from `from` to `to` are after `changes`: more of them when some went in between, fewer
/// when some went; `None` when all did. The whole of a sheet stays whole.
fn follow(changes: &[Change], axis: Axis, mut from: usize, mut to: usize) -> Option<(usize, usize)> {
    let end = axis.count() - 1;
    for change in changes {
        match *change {
            _ if (from, to) == (0, end) => break,
            Change::In(on, at, count) if on == axis => {
                from += if from >= at { count } else { 0 };
                to += if to >= at { count } else { 0 };
                to = to.min(end);
            }
            Change::Out(on, at, count) if on == axis => {
                from = if from >= at { at.max(from.saturating_sub(count)) } else { from };
                to = match to {
                    to if to < at => to,
                    to if to >= at + count => to - count,
                    _ => at.checked_sub(1)?,
                };
            }
            _ => {}
        }
        if from > to {
            return None;
        }
    }
    Some((from, to))
}

/// The row (or column) `x` after `changes`, or the one that took its place.
fn spot(changes: &[Change], axis: Axis, x: usize) -> usize {
    changes.iter().fold(x, |x, change| match *change {
        Change::In(on, at, count) if on == axis && x >= at => (x + count).min(axis.count() - 1),
        Change::Out(on, at, count) if on == axis && x >= at => at.max(x.saturating_sub(count)),
        _ => x,
    })
}

/// The same for the last one of several: the one before takes its place.
fn spot_of_last(changes: &[Change], axis: Axis, x: usize) -> usize {
    changes.iter().fold(x, |x, change| match *change {
        Change::Out(on, at, count) if on == axis && (at..at + count).contains(&x) => at.saturating_sub(1),
        _ => spot(std::slice::from_ref(change), axis, x),
    })
}

/// How many rows (or columns) are above a line that had `x`: what goes in right on the line goes under it.
fn above(changes: &[Change], axis: Axis, x: usize) -> usize {
    changes.iter().fold(x, |x, change| match *change {
        Change::In(on, at, count) if on == axis && x > at => (x + count).min(axis.count() - 1),
        Change::Out(on, at, count) if on == axis && x > at => at.max(x.saturating_sub(count)),
        _ => x,
    })
}

/// How far these rows (or columns) went, all together; `None` when something went in or out among them.
fn slid(changes: &[Change], axis: Axis, from: usize, to: usize) -> Option<isize> {
    let (mut a, mut b) = (from, to);
    for change in changes {
        match *change {
            Change::In(on, at, count) if on == axis && at <= b => {
                (a, b) = (at <= a).then_some((a + count, b + count))?;
            }
            Change::Out(on, at, count) if on == axis && at <= b => {
                (a, b) = (at + count <= a).then(|| (a - count, b - count))?;
            }
            _ => {}
        }
    }
    (b < axis.count()).then_some(a as isize - from as isize)
}

fn landed(changes: &[Change], (r, c): Place) -> Option<Place> {
    Some((follow(changes, Axis::Row, r, r)?.0, follow(changes, Axis::Column, c, c)?.0))
}

fn stretched(changes: &[Change], (from, to): Area) -> Option<Area> {
    let (rows, columns) = (follow(changes, Axis::Row, from.0, to.0)?, follow(changes, Axis::Column, from.1, to.1)?);
    Some(((rows.0, columns.0), (rows.1, columns.1)))
}

// ---------------------------------------------------------------------------------------------------------- in a formula

/// One end of what a formula reads; `$` fixes it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    at: usize,
    fixed: bool,
}

/// The rows and the columns that a formula reads, from one to another; `None` for all of them, as rows in `A:C`.
type Read = [Option<[End; 2]>; 2];

/// The row and the column in `$B$2`, `$B` or `2`.
fn ends(word: &str) -> Option<[Option<End>; 2]> {
    let (is_first, rest) = word.strip_prefix('$').map_or((false, word), |rest| (true, rest));
    let letters = &rest[..rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len())];
    let rest = &rest[letters.len()..];
    let (is_second, digits) = rest.strip_prefix('$').map_or((false, rest), |rest| (true, rest));
    let column = letters.bytes().fold(0, |n, c| n * 26 + usize::from(c.to_ascii_uppercase() - b'A') + 1);
    let is_column = (1..=3).contains(&letters.len()) && column <= COLUMNS;
    let row = digits.parse().ok().filter(|r| (1..=ROWS).contains(r) && digits.bytes().all(|b| b.is_ascii_digit()));
    match (letters.is_empty(), rest.is_empty()) {
        (true, _) if is_first && is_second => None,
        (true, _) => Some([Some(End { at: row? - 1, fixed: is_first || is_second }), None]),
        (_, true) => is_column.then_some([None, Some(End { at: column - 1, fixed: is_first })]),
        _ if is_column => Some([Some(End { at: row? - 1, fixed: is_second }), Some(End { at: column - 1, fixed: is_first })]),
        _ => None,
    }
}

/// What `first`, or `first:last`, reads.
fn read(first: &str, last: Option<&str>) -> Option<Read> {
    let a = ends(first)?;
    let b = last.map_or(Some(a), ends)?;
    let is_same = |i: usize| a[i].is_some() == b[i].is_some() && (last.is_some() || a[i].is_some());
    let both = |i: usize| Some([a[i]?, b[i]?]);
    (is_same(0) && is_same(1)).then(|| [both(0), both(1)])
}

/// `formula` with all it reads as `each` makes it, from the name of its sheet (or none) and its cells; false when they are
/// no more. `[` begins the name of a sheet of another book, and `:` goes between the first and the last of several.
fn rewritten(formula: &str, mut each: impl FnMut(&str, &mut Read) -> bool) -> String {
    let mut out = String::with_capacity(formula.len() + 8);
    let mut at = 0;
    // The sheet written before a cell, by its name and as it is written.
    let mut sheet: Option<(String, &str)> = None;
    while at < formula.len() {
        let rest = &formula[at..];
        let end = piece(rest);
        let is_name = rest.starts_with(is_word);
        if is_name || rest.starts_with('\'') {
            let mut end = end;
            if is_name && sheet.is_none() && !out.ends_with(':') && read(&rest[..end], None).is_none() {
                let more = rest[end..].strip_prefix(':').map_or(0, |after| if after.starts_with(is_word) { piece(after) } else { 0 });
                end += if more > 0 && rest[end + 1 + more..].starts_with('!') { 1 + more } else { 0 };
            }
            if rest[end..].starts_with('!') {
                let name = if is_name { rest[..end].to_owned() } else { rest[1..end - 1].replace("''", "'") };
                sheet = Some((if out.ends_with(']') { format!("[{name}") } else { name }, &rest[..=end]));
                out.push_str(&rest[..=end]);
                at += end + 1;
                continue;
            }
        }
        let of = sheet.take();
        let is_cell = |rest: &str| !rest.starts_with(['(', '[', '!']);
        // The name of another book's cell comes after `]!`.
        if is_name && is_cell(&rest[end..]) && !out.ends_with("]!") {
            let to_last = rest[end..].strip_prefix(':').and_then(|after| {
                let after = of.as_ref().and_then(|(_, written)| after.strip_prefix(written)).unwrap_or(after);
                let last = piece(after);
                let cells = read(&rest[..end], Some(&after[..last])).filter(|_| is_cell(&after[last..]))?;
                Some((cells, rest.len() - after.len() + last))
            });
            if let Some((was, all)) = to_last.or_else(|| Some((read(&rest[..end], None)?, end))) {
                let mut now = was;
                if !each(of.as_ref().map_or("", |o| o.0.as_str()), &mut now) {
                    out.push_str(GONE);
                } else if now == was {
                    out.push_str(&rest[..all]);
                } else {
                    for i in 0..if all > end { 2 } else { 1 } {
                        out.push_str(if i > 0 { ":" } else { "" });
                        let fixed = |end: End| if end.fixed { "$" } else { "" };
                        if let Some(ends) = now[1] {
                            out.push_str(&format!("{}{}", fixed(ends[i]), column(ends[i].at)));
                        }
                        if let Some(ends) = now[0] {
                            out.push_str(&format!("{}{}", fixed(ends[i]), ends[i].at + 1));
                        }
                    }
                }
                at += all;
                continue;
            }
        }
        out.push_str(&rest[..end]);
        at += end;
    }
    out
}

/// What the cells written without `$` in a formula stand for.
#[derive(Clone, Copy)]
enum Mode {
    /// Themselves.
    Cell,
    /// Cells so far from the one that uses the name.
    Name,
    /// Cells so far from each of those the formula is for: along rows, then columns, the first and the last of them, and
    /// the first one now.
    Area([(usize, usize, usize); 2]),
}

/// `ends` after `changes` of the sheet they are in, `own` being those of the sheet of the formula; false when they are
/// gone. For an area, one change at a time.
fn turned_ends(ends: &mut [End; 2], axis: Axis, changes: &[Change], own: &[Change], mode: Mode) -> bool {
    let (first, last) = if ends[0].at > ends[1].at { (1, 0) } else { (0, 1) };
    let (from, to) = (ends[first].at, ends[last].at);
    if (from, to) == (0, axis.count() - 1) {
        return true;
    }
    let follows = |fixed: bool| fixed || matches!(mode, Mode::Cell);
    if let Mode::Area(cells) = mode
        && !(ends[0].fixed && ends[1].fixed)
    {
        let (a, b, now) = cells[axis as usize];
        let most = axis.count() as isize;
        let further = |end: &mut End, by: isize| end.at = (end.at as isize + by).rem_euclid(most) as usize;
        // From the first rows, the last ones are those above: Excel goes round. That distance stays.
        let is_round = |end: &End| !end.fixed && end.at > a + axis.count() / 2;
        if a == b && !ends.iter().any(is_round) {
            // For one cell, all that it reads can be followed; what is not fixed is then written as from the first cell now.
            let Some(new) = follow(changes, axis, from, to) else { return false };
            (ends[first].at, ends[last].at) = new;
            let by = follow(own, axis, a, a).map_or(0, |(at, _)| now as isize - at as isize);
            ends.iter_mut().filter(|e| !e.fixed).for_each(|e| further(e, by));
            return true;
        }
        for (i, end) in ends.iter_mut().enumerate() {
            if end.fixed {
                end.at = if i == last && from != to { spot_of_last(changes, axis, end.at) } else { spot(changes, axis, end.at) };
                continue;
            }
            if is_round(end) {
                further(end, now as isize - a as isize);
                continue;
            }
            // Where the cells and what they read each go on together, that distance is another; else it stays.
            let read_to = (end.at + b - a).min(axis.count() - 1);
            if follow(changes, axis, end.at, read_to).is_none() {
                return false;
            }
            let more = match (slid(own, axis, a, b), slid(changes, axis, end.at, read_to)) {
                (Some(cells), Some(read)) => read - cells,
                _ => 0,
            };
            further(end, now as isize - a as isize + more);
        }
        return true;
    }
    match (follows(ends[first].fixed), follows(ends[last].fixed)) {
        (true, true) => match follow(changes, axis, from, to) {
            Some(new) => (ends[first].at, ends[last].at) = new,
            None => return false,
        },
        (true, false) => ends[first].at = spot(changes, axis, from),
        (false, true) => ends[last].at = spot_of_last(changes, axis, to),
        (false, false) => {}
    }
    true
}

/// What was done to the rows and the columns of each sheet of a book.
pub(super) struct Turns {
    names: Vec<String>,
    lists: Vec<Vec<Change>>,
    /// Of all the sheets, in their order.
    all: Vec<(usize, Change)>,
}

impl Turns {
    pub(super) fn new(book: &Book, changes: &[(usize, Change)]) -> Self {
        let mut lists = vec![vec![]; book.sheets.len()];
        changes.iter().for_each(|(s, change)| lists[*s].push(change.clone()));
        Self { names: book.sheets.iter().map(|s| s.name.to_lowercase()).collect(), lists, all: changes.to_vec() }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lists.iter().all(Vec::is_empty)
    }

    /// Whether rows or columns came or went.
    pub(super) fn moves(&self) -> bool {
        self.lists.iter().flatten().any(Change::moves)
    }

    pub(super) fn landed(&self, (s, r, c): At) -> Option<At> {
        landed(&self.lists[s], (r, c)).map(|(r, c)| (s, r, c))
    }

    fn of(&self, name: &str) -> &[Change] {
        let name = name.to_lowercase();
        self.names.iter().position(|n| *n == name).map_or(&[], |s| self.lists[s].as_slice())
    }

    /// `formula`, of the sheet `own`, that still reads the cells it read.
    fn formula(&self, formula: &str, own: &str, mode: Mode) -> String {
        Self::turned(formula, own, mode, |name| self.of(name))
    }

    fn turned<'a>(formula: &str, own: &str, mode: Mode, of: impl Fn(&str) -> &'a [Change]) -> String {
        let of_own = of(own);
        rewritten(formula, |sheet, read| {
            let changes = if sheet.is_empty() { of_own } else { of(sheet) };
            let turned = |axis: Axis| read[axis as usize].as_mut().is_none_or(|ends| turned_ends(ends, axis, changes, of_own, mode));
            AXES.map(turned) == [true, true]
        })
    }

    /// The same for a formula of all the cells that `bounds` finds in `list`, written as from the first of them.
    fn formula_along(&self, formula: &str, own: &str, list: &str, bounds: impl Fn(&str) -> [(usize, usize); 2]) -> String {
        let (mut formula, mut list, name) = (formula.to_owned(), list.to_owned(), own.to_lowercase());
        for (s, change) in &self.all {
            let changes = std::slice::from_ref(change);
            let Some(new) = (if self.names[*s] == name { cells_after(&list, changes) } else { Some(list.clone()) }) else { break };
            let (was, now) = (bounds(&list), bounds(&new));
            let mode = Mode::Area([0, 1].map(|i| (was[i].0, was[i].1, now[i].0)));
            formula = Self::turned(&formula, own, mode, |name| if self.names[*s] == name.to_lowercase() { changes } else { &[] });
            list = new;
        }
        formula
    }
}

// ------------------------------------------------------------------------------------------------------------ in the book

/// What a step did to the rows and columns of a sheet, and what takes it back.
#[derive(Clone, Default)]
pub(super) struct Lines {
    pub(super) s: usize,
    pub(super) change: Change,
    /// The formulas that now read elsewhere, where they are after it, as they are not now.
    pub(super) texts: Vec<(At, Box<str>)>,
    /// The sheet as it was, without its cells; and the rows taken out, or what was in the columns taken out of each row.
    pub(super) was: Sheet,
    pub(super) gone: Vec<Vec<Cell>>,
}

impl Lines {
    /// The cells it takes room for.
    pub(super) fn room(&self) -> usize {
        self.texts.len() + self.was.blanks.len() + self.gone.iter().map(|row| row.len() + 1).sum::<usize>()
    }

    pub(super) fn swap_texts(&mut self, book: &mut Book) {
        for (at, text) in &mut self.texts {
            let cell = book.cell_mut(*at);
            std::mem::swap(cell.formula.get_or_insert_default(), text);
            // Without a value, a formula shows itself.
            if cell.value == Value::Empty && !cell.text.is_empty() {
                cell.text = format!("={}", cell.formula.as_deref().unwrap_or_default());
            }
        }
    }
}

/// The formulas that change, where they will be, and those whose value may be another one, in the same way.
type After = (Vec<(At, Box<str>)>, Vec<At>);

impl Book {
    /// Why this cannot be done to the sheet `s` here, if it cannot.
    pub(super) fn fits(&self, s: usize, change: &Change) -> Result<(), String> {
        let sheet = &self.sheets[s];
        let no = |why: &str| Err(why.to_owned());
        if sheet.protected {
            return no("The sheet is protected: its rows and columns stay as they are");
        }
        if let Change::Wide(columns, width) = change {
            return match () {
                _ if columns.end > COLUMNS => no("The sheet has no such column"),
                _ if !(0.0..=255.0).contains(width) => no("A column is 255 letters wide at most"),
                _ => Ok(()),
            };
        }
        if sheet.cut {
            return no("Too big: Pier shows only the first rows of this sheet, add or take out rows and columns in Excel");
        }
        if let Some(why) = &sheet.fixed {
            return Err(why.clone());
        }
        let name = |axis: Axis| if axis == Axis::Row { "row" } else { "column" };
        let arrays = || sheet.arrays.iter().map(|(from, to)| (*from, *to));
        match *change {
            Change::In(axis, at, count) => {
                let is_inside = |(from, to): &Area| (axis.of(*from) + 1..=axis.of(*to)).contains(&at);
                if at >= axis.count() || count >= axis.count() {
                    return no("There is no room for it in the sheet");
                }
                if arrays().any(|a| is_inside(&a)) {
                    return no("It would cut an array formula in two: change it in Excel");
                }
                if axis == Axis::Column && sheet.tables.iter().any(is_inside) {
                    return no("It would be inside a table: add a column to a table in Excel");
                }
                let full = |cell: &Cell| cell.value != Value::Empty || cell.formula.is_some() || cell.look != 0;
                let ends = sheet.rows.iter().enumerate().filter_map(|(r, row)| Some((r, row.iter().rposition(full)?)));
                let areas = sheet.merges.iter().copied().chain(arrays()).chain(sheet.tables.iter().copied()).map(|a| a.1);
                let whole = |x: &usize| *x < axis.count() - 1 || !sheet.merges.iter().any(|m| axis.of(m.0) == 0 && axis.of(m.1) == *x);
                let last = ends.chain(areas).chain(sheet.blanks.iter().map(|b| b.0)).chain([sheet.noted]);
                let last = last.map(|at| axis.of(at)).filter(whole).max().unwrap_or(0);
                if last >= at && last + count >= axis.count() {
                    return Err(format!("The last {}s of the sheet are not empty: there is no room for more", name(axis)));
                }
                if at + count > axis.count() {
                    return no("There is no room for it in the sheet");
                }
                let held = |at: usize| match axis {
                    Axis::Row => sheet.rows.get(at).map_or(0, Vec::len),
                    Axis::Column => sheet.rows.len(),
                };
                let cells: usize = self.sheets.iter().flat_map(|s| &s.rows).map(|r| r.len() + 1).sum();
                if cells + count.saturating_mul(1 + at.checked_sub(1).map_or(0, held)) > CELLS {
                    return Err(format!("Too many {}s: the book would be too big for Pier", name(axis)));
                }
            }
            Change::Out(axis, at, count) => {
                let gone = |x: usize| (at..at + count).contains(&x);
                let is_cut = |(from, to): &Area| {
                    let (from, to) = (axis.of(*from), axis.of(*to));
                    from < at + count && to >= at && !(gone(from) && gone(to))
                };
                let touches = |(from, to): &Area| axis.of(*from) < at + count && axis.of(*to) >= at;
                if arrays().any(|a| is_cut(&a)) {
                    return no("It would cut an array formula in two: change it in Excel");
                }
                if axis == Axis::Column && sheet.tables.iter().any(touches) {
                    return no("This column belongs to a table: take it out in Excel");
                }
                if axis == Axis::Row && sheet.heads.iter().any(touches) {
                    return no("The headings and totals of a table are taken out in Excel");
                }
                // The rows between the headings and the totals.
                let within = |a: &Area, b: &Area| a.0.0 >= b.0.0 && a.1.0 <= b.1.0 && a.0.1 >= b.0.1 && a.1.1 <= b.1.1;
                let left = |t: &Area| (t.0.0..=t.1.0).filter(|r| !gone(*r)).count() > sheet.heads.iter().filter(|h| within(h, t)).count();
                if axis == Axis::Row && sheet.tables.iter().any(|t| touches(t) && !left(t)) {
                    return no("A table keeps one row at least under its headings");
                }
                for ((from, to), columns) in &sheet.filters {
                    let is_all = axis == Axis::Column && gone(from.1) && gone(to.1);
                    if is_all || axis == Axis::Row && gone(from.0) || axis == Axis::Column && columns.iter().any(|c| gone(*c)) {
                        return no("It has a filter: take the filter off in Excel first");
                    }
                }
            }
            Change::Wide(..) => {}
        }
        Ok(())
    }

    /// The formulas of the book once this is done to the sheet `s`.
    pub(super) fn formulas_after(&self, s: usize, change: &Change) -> Result<After, String> {
        let (mut texts, mut wait) = (vec![], vec![]);
        if !change.moves() {
            return Ok((texts, wait));
        }
        let changes = std::slice::from_ref(change);
        let name = self.sheets[s].name.to_lowercase();
        let place_of = |name: &str| self.names.iter().position(|n| n.to_lowercase() == name);
        // `Jan:Mar` is all the sheets between the two.
        let is_among = |sheets: &str| {
            let mut ends = sheets.split(':').map(place_of);
            match (ends.next().flatten(), ends.next().flatten(), place_of(&name)) {
                (Some(a), Some(b), Some(s)) => (a.min(b)..=a.max(b)).contains(&s),
                _ => true,
            }
        };
        for (i, sheet) in self.sheets.iter().enumerate() {
            for (r, row) in sheet.rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    let Some(formula) = cell.formula.as_deref() else { continue };
                    let Some(at) = change.landed(s, (i, r, c)) else { continue };
                    // What is read is not only somewhere else: cells came or went in it.
                    let (mut other, mut across) = (false, false);
                    let new = rewritten(formula, |of, read| {
                        let of = of.to_lowercase();
                        if of.contains(':') && !of.starts_with('[') {
                            across |= is_among(&of);
                        }
                        if if of.is_empty() { i != s } else { of != name } {
                            return true;
                        }
                        let turned = |axis: Axis| {
                            if !change.is_on(axis) {
                                return true;
                            }
                            let Some(ends) = &mut read[axis as usize] else {
                                other = true;
                                return true;
                            };
                            let (from, to) = (ends[0].at.min(ends[1].at), ends[0].at.max(ends[1].at));
                            other |= slid(changes, axis, from, to).is_none();
                            turned_ends(ends, axis, changes, changes, Mode::Cell)
                        };
                        AXES.map(turned) == [true, true]
                    });
                    if across {
                        let at = format!("{}{} of {}", column(c), r + 1, sheet.name);
                        return Err(format!("The formula in {at} reads several sheets at once: {IN_EXCEL}"));
                    }
                    if new.encode_utf16().count() > FORMULA {
                        return Err(format!("The formula in {}{} of {} would be too long", column(c), r + 1, sheet.name));
                    }
                    let is_new = new != formula;
                    // These say where a cell is.
                    let says = || ["ROW(", "COLUMN(", "CELL("].iter().any(|f| formula.contains(f));
                    if other || (is_new || at != (i, r, c)) && says() {
                        wait.push(at);
                    }
                    if is_new {
                        texts.push((at, new.into()));
                    }
                }
            }
        }
        Ok((texts, wait))
    }

    /// The looks of what goes in, as the row (or column) before it has them: for each cell that has its own, its place
    /// along it.
    fn looks_before(&self, s: usize, axis: Axis, at: usize) -> Vec<(usize, u32)> {
        let Some(before) = at.checked_sub(1) else { return vec![] };
        let sheet = &self.sheets[s];
        let mut out: Vec<(usize, u32)> = vec![];
        let mut add = |place: Place, look: u32| {
            if look != sheet.look_under(place) {
                out.push((if axis == Axis::Row { place.1 } else { place.0 }, look));
            }
        };
        let own = |cell: &&Cell| cell.value != Value::Empty || cell.formula.is_some() || cell.look != 0;
        match axis {
            Axis::Row => {
                let row = sheet.rows.get(before).into_iter().flatten().enumerate();
                row.filter(|(_, cell)| own(cell)).for_each(|(c, cell)| add((before, c), cell.look));
            }
            Axis::Column => {
                let cells = sheet.rows.iter().enumerate().filter_map(|(r, row)| Some((r, row.get(before).filter(own)?)));
                cells.for_each(|(r, cell)| add((r, before), cell.look));
            }
        }
        let blanks =
            sheet.blanks.iter().filter(|(place, _)| axis.of(*place) == before && self.cell((s, place.0, place.1)).is_none_or(|c| !own(&c)));
        blanks.for_each(|(place, look)| add(*place, *look));
        out.sort_unstable();
        out
    }

    /// Does to the sheet what `lines` says, but for the formulas.
    pub(super) fn lay(&mut self, lines: &mut Lines) {
        let changes = std::slice::from_ref(&lines.change);
        let fresh = match lines.change {
            Change::In(axis, at, _) => self.looks_before(lines.s, axis, at),
            _ => vec![],
        };
        let has_fill = |look: u32| self.looks.get(look as usize).is_some_and(|l| l.fill.is_some());
        let filled: Vec<(usize, u32)> = fresh.iter().filter(|f| has_fill(f.1)).copied().collect();
        let sheet = &mut self.sheets[lines.s];
        let mut rows = std::mem::take(&mut sheet.rows);
        lines.was = sheet.clone();
        lines.gone.clear();
        let cell = |look: u32| Cell { look, ..Default::default() };
        match lines.change {
            Change::Wide(ref columns, width) => {
                sheet.widths.extend(columns.clone().map(|c| (c, width)));
                sheet.rows = rows;
                return;
            }
            Change::In(Axis::Row, at, count) if at < rows.len() || at == rows.len() && !filled.is_empty() => {
                let mut row = vec![];
                for (c, look) in &filled {
                    row.resize_with(*c, Cell::default);
                    row.push(cell(*look));
                }
                rows.splice(at..at, std::iter::repeat_n(row, count));
            }
            Change::In(Axis::Column, at, count) => {
                let mut filled = filled.iter().peekable();
                for (r, row) in rows.iter_mut().enumerate() {
                    let new = filled.next_if(|f| f.0 == r).map(|f| f.1);
                    if at < row.len() || at == row.len() && new.is_some() {
                        row.splice(at..at, std::iter::repeat_n(cell(new.unwrap_or(0)), count));
                    }
                }
            }
            Change::In(..) => {}
            Change::Out(Axis::Row, at, count) => {
                let end = rows.len();
                lines.gone = rows.drain(at.min(end)..(at + count).min(end)).collect();
            }
            Change::Out(Axis::Column, at, count) => {
                let cut = |row: &mut Vec<Cell>| row.drain(at.min(row.len())..(at + count).min(row.len())).collect();
                lines.gone = rows.iter_mut().map(cut).collect();
            }
        }
        sheet.rows = rows;
        let area = |area: &Area| stretched(changes, *area);
        // Of one cell only, there is nothing left to merge.
        sheet.merges = sheet.merges.iter().filter_map(area).filter(|m| m.0 != m.1).collect();
        sheet.heads = sheet.heads.iter().filter_map(area).collect();
        sheet.tables = sheet.tables.iter().filter_map(area).collect();
        sheet.arrays = sheet.arrays.iter().filter_map(|(from, to)| area(&(*from, *to))).collect();
        sheet.noted = (spot(changes, Axis::Row, sheet.noted.0), spot(changes, Axis::Column, sheet.noted.1));
        let columns = |list: &[usize]| list.iter().map(|c| spot(changes, Axis::Column, *c)).collect();
        sheet.filters = sheet.filters.iter().filter_map(|(all, list)| Some((area(all)?, columns(list)))).collect();
        sheet.blanks = sheet.blanks.iter().filter_map(|(at, look)| Some((landed(changes, *at)?, *look))).collect();
        let rows = sheet.hidden.iter().filter_map(|h| Some(follow(changes, Axis::Row, h.0, h.0)?.0));
        sheet.hidden = rows.enumerate().map(|(i, r)| (r, r - i)).collect();
        sheet.row_looks = sheet.row_looks.iter().filter_map(|(r, look)| Some((follow(changes, Axis::Row, *r, *r)?.0, *look))).collect();
        let widths = |(c, width): (&usize, &f32)| Some((follow(changes, Axis::Column, *c, *c)?.0, *width));
        sheet.widths = sheet.widths.iter().filter_map(widths).collect();
        let looks = sheet.column_looks.iter().filter_map(|&(from, to, look)| {
            let (from, to) = follow(changes, Axis::Column, from, to.min(COLUMNS - 1))?;
            Some((from, to, look))
        });
        sheet.column_looks = looks.collect();
        let Change::In(axis, at, count) = lines.change else { return };
        let new = at..at + count;
        let place = |x: usize, other: usize| if axis == Axis::Row { (x, other) } else { (other, x) };
        sheet.blanks.extend(new.clone().flat_map(|x| fresh.iter().map(move |(other, look)| (place(x, *other), *look))));
        sheet.blanks.sort_unstable();
        let Some(before) = at.checked_sub(1) else { return };
        if axis == Axis::Row {
            if let Some(look) = sheet.row_looks.get(&before).copied() {
                sheet.row_looks.extend(new.map(|r| (r, look)));
            }
            return;
        }
        let is_new = |l: &(usize, usize, u32)| (l.0..=l.1).contains(&at);
        let look = sheet.column_looks.iter().find(|l| (l.0..=l.1).contains(&before)).copied();
        if let Some((_, _, look)) = look.filter(|l| !is_new(l)) {
            sheet.column_looks.push((at, at + count - 1, look));
        }
        // Beside a hidden column, a new one shows.
        let width = sheet.widths.get(&before).copied().map(|w| if w > 0.0 { Some(w) } else { look.map(|_| USUAL) });
        if let Some(width) = width.flatten() {
            sheet.widths.extend(new.map(|c| (c, width)));
        }
    }

    /// Takes it back.
    pub(super) fn unlay(&mut self, lines: &mut Lines) {
        let sheet = &mut self.sheets[lines.s];
        let mut rows = std::mem::take(&mut sheet.rows);
        let gone = std::mem::take(&mut lines.gone);
        match lines.change {
            Change::Wide(..) => {}
            Change::In(Axis::Row, at, count) => drop(rows.drain(at.min(rows.len())..(at + count).min(rows.len()))),
            Change::In(Axis::Column, at, count) => {
                rows.iter_mut().for_each(|row| drop(row.drain(at.min(row.len())..(at + count).min(row.len()))));
            }
            Change::Out(Axis::Row, at, _) => {
                let at = at.min(rows.len());
                drop(rows.splice(at..at, gone));
            }
            Change::Out(Axis::Column, at, _) => {
                for (row, gone) in rows.iter_mut().zip(gone).filter(|(_, gone)| !gone.is_empty()) {
                    drop(row.splice(at..at, gone));
                }
            }
        }
        *sheet = std::mem::take(&mut lines.was);
        sheet.rows = rows;
    }
}

// ----------------------------------------------------------------------------------------------------------- in the file

const DAMAGED: &str = "The file is damaged.";

/// The parts with formulas and shapes, by the end of their types.
const DRAWN: [&str; 4] = ["drawing+xml", "chart+xml", "chartshapes+xml", "chartex+xml"];

/// The rows (or columns) that follow one another in a sheet: the first, how many, where they were in the file; for those
/// that came, the one they look like.
#[derive(Clone, Copy)]
struct Span {
    from: usize,
    count: usize,
    is_new: bool,
    was: Option<usize>,
}

fn spans(changes: &[Change], axis: Axis) -> Vec<Span> {
    let mut all = vec![Span { from: 0, count: axis.count(), is_new: false, was: Some(0) }];
    let after = |s: &Span, by: usize| Span {
        from: s.from + by,
        count: s.count - by,
        was: if s.is_new { s.was } else { s.was.map(|w| w + by) },
        ..*s
    };
    for change in changes {
        let (Change::In(on, at, count) | Change::Out(on, at, count)) = *change else { continue };
        if on != axis {
            continue;
        }
        let is_in = matches!(change, Change::In(..));
        let mut new = vec![];
        for s in all {
            let end = s.from + s.count;
            if s.from < at {
                new.push(Span { count: end.min(at) - s.from, ..s });
            }
            if is_in && (s.from..end).contains(&at) {
                let before = new.last().map(|b: &Span| if b.is_new { b.was } else { b.was.map(|w| w + b.count - 1) });
                new.push(Span { from: at, count, is_new: true, was: before.flatten() });
            }
            let start = if is_in { at } else { at + count };
            if end > start {
                let rest = after(&s, start.saturating_sub(s.from));
                new.push(Span { from: if is_in { rest.from + count } else { rest.from - count }, ..rest });
            }
        }
        // What was taken out leaves as many empty ones at the end.
        let end = new.last().map_or(0, |s| s.from + s.count);
        if end < axis.count() {
            new.push(Span { from: end, count: axis.count() - end, is_new: false, was: None });
        }
        all = new;
    }
    all
}

fn span(all: &[Span], x: usize) -> Option<&Span> {
    all[..all.partition_point(|s| s.from <= x)].last().filter(|s| x < s.from + s.count)
}

/// The text in `node` made another one.
fn retext(node: Node, new: &str) -> Option<Patch> {
    let range = node.first_child()?.range().start..node.last_child()?.range().end;
    (node.text() != Some(new)).then(|| (range, escape(new)))
}

fn number(node: Node) -> Option<usize> {
    node.text()?.trim().parse().ok()
}

/// Cells as the file lists them, `A1 B2:C3`, after `changes`; `None` when all are gone.
fn cells_after(list: &str, changes: &[Change]) -> Option<String> {
    let one = |cells: &str| {
        rewritten(cells, |_, read| {
            AXES.map(|a| read[a as usize].as_mut().is_none_or(|e| turned_ends(e, a, changes, changes, Mode::Cell))) == [true, true]
        })
    };
    let all: Vec<String> = list.split_whitespace().map(one).filter(|c| c != GONE).collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// The first and the last row of cells listed so, and their columns.
fn bounds(list: &str) -> [(usize, usize); 2] {
    let one = |cells: &str| {
        let (first, last) = cells.split_once(':').map_or((cells, None), |(a, b)| (a, Some(b)));
        read(first, last)
    };
    let all: Vec<Read> = list.split_whitespace().filter_map(one).collect();
    AXES.map(|axis| {
        let ends = |r: &Read| r[axis as usize].map_or((0, axis.count() - 1), |e| (e[0].at.min(e[1].at), e[0].at.max(e[1].at)));
        all.iter().map(ends).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or((0, 0))
    })
}

/// The things in `list` that name cells in their attribute `name`: those gone are taken out, and `list` with the last of
/// them. `each` is for the formulas in the others.
fn listed(text: &str, list: Node, name: &str, changes: &[Change], mut each: impl FnMut(Node, &str, &mut Vec<Patch>)) -> Vec<Patch> {
    let mut patches = vec![];
    let (mut before, mut after) = (0, 0);
    for item in list.children().filter(Node::is_element) {
        let Some(was) = item.attribute(name) else { continue };
        before += 1;
        // Of one cell only, there is nothing left to merge.
        let is_merge = |new: &String| !is(&item, "mergeCell") || area(new).is_some_and(|a| a.0 != a.1);
        match cells_after(was, changes).filter(is_merge) {
            Some(new) => {
                after += 1;
                each(item, was, &mut patches);
                patches.extend(attribute(text, item, name, Some(&new)));
            }
            None => patches.push((item.range(), String::new())),
        }
    }
    if after == 0 && before > 0 {
        return vec![(list.range(), String::new())];
    }
    if after < before && list.has_attribute("count") {
        patches.extend(attribute(text, list, "count", Some(&after.to_string())));
    }
    patches
}

/// How a list was sorted.
fn sorted(text: &str, node: Node, changes: &[Change]) -> Vec<Patch> {
    let Some(new) = node.attribute("ref").and_then(|r| cells_after(r, changes)) else { return vec![(node.range(), String::new())] };
    let mut patches = listed(text, node, "ref", changes, |_, _, _| {});
    if !patches.iter().any(|p| p.0 == node.range()) {
        patches.extend(attribute(text, node, "ref", Some(&new)));
    }
    patches
}

/// A filter: its columns are counted from its first one.
fn filtered(text: &str, node: Node, changes: &[Change]) -> Vec<Patch> {
    let Some((was, new)) = node.attribute("ref").and_then(|r| Some((r, cells_after(r, changes)?))) else {
        return vec![(node.range(), String::new())];
    };
    let (first, now) = (bounds(was)[1].0, bounds(&new)[1].0);
    let mut patches: Vec<Patch> = attribute(text, node, "ref", Some(&new)).into_iter().collect();
    for child in node.children() {
        if is(&child, "sortState") {
            patches.extend(sorted(text, child, changes));
        } else if let Some(id) = child.attribute("colId").and_then(|c| c.parse::<usize>().ok()) {
            match follow(changes, Axis::Column, first + id, first + id) {
                Some((c, _)) => patches.extend(attribute(text, child, "colId", Some(&(c - now).to_string()))),
                None => patches.push((child.range(), String::new())),
            }
        }
    }
    patches
}

/// A column, or several alike, in the file: from one to another, with their other attributes.
type Columns = (usize, usize, Vec<(String, String)>);

fn columns(text: &str, node: Option<Node>, changes: &[Change], x: &str) -> String {
    let mut all: Vec<Columns> = vec![];
    for col in node.iter().flat_map(|n| n.children()).filter(|n| is(n, "col")) {
        let n = |name: &str| col.attribute(name).and_then(|v| v.parse::<usize>().ok());
        let (Some(min), Some(max)) = (n("min"), n("max")) else { continue };
        let others = col.attributes().filter(|a| !matches!(a.name(), "min" | "max"));
        all.push((min.max(1) - 1, max.clamp(1, COLUMNS) - 1, others.map(|a| (a.name().to_owned(), text[a.range()].to_owned())).collect()));
    }
    let own = |name: &str, value: String| (name.to_owned(), format!("{name}=\"{value}\""));
    for change in changes {
        let mut new: Vec<Columns> = vec![];
        // The part of `all` from one column to another.
        let part = |from: usize, to: usize| {
            all.iter().filter(move |c| c.0 <= to && c.1 >= from).map(move |c| (c.0.max(from), c.1.min(to), c.2.clone())).collect::<Vec<_>>()
        };
        match *change {
            Change::In(Axis::Column, at, count) => {
                if let Some(before) = at.checked_sub(1) {
                    new.extend(part(0, before));
                    for (_, _, mut look) in part(before, before) {
                        // Beside a hidden column, a new one shows.
                        if look.iter().any(|a| a.0 == "hidden" && !a.1.contains('0') && !a.1.contains("false")) {
                            look.retain(|a| a.0 == "style");
                            if look.is_empty() {
                                continue;
                            }
                            look.push(own("width", USUAL.to_string()));
                        }
                        look.retain(|a| a.0 != "collapsed");
                        new.push((at, (at + count).min(COLUMNS) - 1, look));
                    }
                }
                let rest = part(at, COLUMNS - 1).into_iter().filter(|c| c.0 + count < COLUMNS);
                new.extend(rest.map(|(from, to, look)| (from + count, (to + count).min(COLUMNS - 1), look)));
            }
            Change::Out(Axis::Column, at, count) => {
                new.extend(at.checked_sub(1).map(|before| part(0, before)).unwrap_or_default());
                new.extend(part(at + count, COLUMNS - 1).into_iter().map(|(from, to, look)| (from - count, to - count, look)));
            }
            Change::Wide(ref wide, width) => {
                new.extend(wide.start.checked_sub(1).map(|before| part(0, before)).unwrap_or_default());
                let mut next = wide.start;
                let mut look = vec![own("width", width.to_string()), own("customWidth", "1".into())];
                look.extend((width == 0.0).then(|| own("hidden", "1".into())));
                for (from, to, mut other) in part(wide.start, wide.end - 1) {
                    if from > next {
                        new.push((next, from - 1, look.clone()));
                    }
                    other.retain(|a| !matches!(a.0.as_str(), "width" | "customWidth" | "hidden" | "bestFit"));
                    other.extend(look.clone());
                    new.push((from, to, other));
                    next = to + 1;
                }
                if next < wide.end {
                    new.push((next, wide.end - 1, look));
                }
                new.extend(part(wide.end, COLUMNS - 1));
            }
            _ => continue,
        }
        new.dedup_by(|b, a| {
            let is_same = a.1 + 1 == b.0 && a.2 == b.2;
            a.1 = if is_same { b.1 } else { a.1 };
            is_same
        });
        all = new;
    }
    let col = |(from, to, look): &Columns| {
        let look: String = look.iter().map(|a| format!(" {}", a.1)).collect();
        format!("<{x}col min=\"{}\" max=\"{}\"{look}/>", from + 1, to + 1)
    };
    let all: String = all.iter().map(col).collect();
    if all.is_empty() { all } else { format!("<{x}cols>{all}</{x}cols>") }
}

/// The sizes of the rows, then of the columns of a sheet, in the unit of its drawings.
struct Sizes([(HashMap<usize, f64>, f64); 2]);

impl Sizes {
    fn of(text: &str) -> Result<Self, String> {
        let xml = super::super::super::xml(text)?;
        let root = xml.root_element();
        let n = |node: Node, name: &str| node.attribute(name).and_then(|v| v.parse::<f64>().ok());
        let points = |n: f64| n * 12700.0;
        // Of 7 dots a letter, as with Excel's own font: what counts is that a column is as wide before and after.
        let letters = |n: f64| (n * 7.0).round() * 9525.0;
        let usual = child(root, "sheetFormatPr");
        let height = points(usual.and_then(|f| n(f, "defaultRowHeight")).unwrap_or(15.0));
        let width = letters(usual.and_then(|f| n(f, "defaultColWidth")).unwrap_or(f64::from(USUAL)));
        let (mut heights, mut widths) = (HashMap::new(), HashMap::new());
        for (r, row) in child(root, "sheetData").into_iter().flat_map(rows) {
            let own = if is_on(&row, "hidden") { Some(0.0) } else { n(row, "ht").map(points) };
            heights.extend(own.map(|h| (r, h)));
        }
        for col in child(root, "cols").iter().flat_map(|c| c.children()).filter(|c| is(c, "col")) {
            let own = if is_on(&col, "hidden") { 0.0 } else { n(col, "width").map_or(width, letters) };
            let (Some(min), Some(max)) = (n(col, "min"), n(col, "max")) else { continue };
            widths.extend(((min as usize).max(1)..=(max as usize).min(COLUMNS)).map(|c| (c - 1, own)));
        }
        Ok(Self([(heights, height), (widths, width)]))
    }

    fn get(&self, axis: Axis, x: usize) -> f64 {
        let (own, usual) = &self.0[axis as usize];
        own.get(&x).copied().unwrap_or(*usual)
    }

    /// How far one place is from another: a row (or a column), and how far in it.
    fn between(&self, axis: Axis, from: (usize, f64), to: (usize, f64)) -> f64 {
        let within = |(x, off): (usize, f64)| off.min(self.get(axis, x));
        (from.0..to.0).map(|x| self.get(axis, x)).sum::<f64>() + within(to) - within(from)
    }

    /// The place so far after another.
    fn after(&self, axis: Axis, (mut x, off): (usize, f64), by: f64) -> (usize, f64) {
        let mut left = off + by;
        while left >= self.get(axis, x) && x + 1 < axis.count() {
            left -= self.get(axis, x);
            x += 1;
        }
        (x, left)
    }
}

/// Where the pictures and charts of a sheet are: they move with its cells, and grow with them or keep their size, as each
/// one says.
fn anchored(xml: &roxmltree::Document, changes: &[Change], was: &Sizes, now: &Sizes) -> Vec<Patch> {
    let mut patches = vec![];
    for anchor in xml.descendants().filter(|n| is(n, "twoCellAnchor") || is(n, "oneCellAnchor")) {
        for (axis, name, off) in [(Axis::Row, "row", "rowOff"), (Axis::Column, "col", "colOff")] {
            if !changes.iter().any(|c| c.is_on(axis)) {
                continue;
            }
            let ends = ["from", "to"].map(|end| {
                let end = child(anchor, end)?;
                Some((child(end, name)?, child(end, off)?))
            });
            let place = |(x, off): (Node, Node)| Some((number(x)?, off.text()?.trim().parse::<f64>().ok()?));
            let Some(from) = ends[0].and_then(place) else { continue };
            let to = ends[1].and_then(place);
            let is_there = |x: usize| follow(changes, axis, x, x).is_some();
            let start = (spot(changes, axis, from.0), if is_there(from.0) { from.1 } else { 0.0 });
            let new = match (to, anchor.attribute("editAs")) {
                (Some(to), Some("oneCell")) => [start, now.after(axis, start, was.between(axis, from, to))],
                (Some(to), Some("absolute")) => {
                    let start = now.after(axis, (0, 0.0), was.between(axis, (0, 0.0), from));
                    [start, now.after(axis, start, was.between(axis, from, to))]
                }
                (Some(to), _) => {
                    // At the very top of a row, it ends under the one before.
                    let last = if to.1 > 0.0 || to.0 == from.0 { to.0 } else { to.0 - 1 };
                    let end = match follow(changes, axis, from.0, last) {
                        Some((_, end)) if last == to.0 && is_there(last) => (end, to.1),
                        Some((_, end)) => (end + 1, 0.0),
                        None => start,
                    };
                    [start, end]
                }
                (None, _) => [start, start],
            };
            for ((nodes, new), was) in ends.iter().zip(new).zip([Some(from), to]) {
                if let Some((x, off)) = nodes.filter(|_| was != Some(new)) {
                    patches.extend(retext(x, &new.0.to_string()));
                    patches.extend(retext(off, &(new.1.round() as i64).to_string()));
                }
            }
        }
    }
    patches
}

/// The notes on cells: a list of them, then how each is drawn.
fn noted(text: &str, changes: &[Change]) -> Result<String, String> {
    let xml = super::super::super::xml(text)?;
    let mut patches = vec![];
    for node in xml.descendants() {
        if is(&node, "comment") || is(&node, "threadedComment") {
            match node.attribute("ref").and_then(|r| cells_after(r, changes)) {
                Some(new) => patches.extend(attribute(text, node, "ref", Some(&new))),
                None => patches.push((node.range(), String::new())),
            }
        }
        let Some(data) = child(node, "ClientData").filter(|_| is(&node, "shape")) else { continue };
        let cell = child(data, "Row").and_then(|r| Some((r, child(data, "Column")?)));
        let Some((row, col)) = cell else { continue };
        let at = (number(row).ok_or(DAMAGED)?, number(col).ok_or(DAMAGED)?);
        let Some(new) = landed(changes, at) else {
            patches.push((node.range(), String::new()));
            continue;
        };
        patches.extend(retext(row, &new.0.to_string()));
        patches.extend(retext(col, &new.1.to_string()));
        if let Some(anchor) = child(data, "Anchor") {
            // Its box goes as far as its cell: the column, the row, then the other corner, each with how far in it.
            let by = [(new.1, at.1), (new.0, at.0)].map(|(new, was)| new as isize - was as isize);
            let numbers = anchor.text().unwrap_or_default().split(',').enumerate();
            let moved = numbers.map(|(i, n)| match n.trim().parse::<usize>() {
                Ok(n) if i % 2 == 0 => n.saturating_add_signed(by[i / 2 % 2]).to_string(),
                _ => n.trim().to_owned(),
            });
            patches.extend(retext(anchor, &moved.collect::<Vec<_>>().join(", ")).filter(|_| by != [0, 0]));
        }
    }
    Ok(patched(text, patches))
}

impl Turns {
    fn patch(&self, node: Node, own: &str, mode: Mode) -> Option<Patch> {
        retext(node, &self.formula(node.text()?, own, mode))
    }

    /// The parts of the file that change, but for what is written in cells.
    pub(super) fn carried(&self, zip: &Zip, book: &Book) -> Result<BTreeMap<String, String>, String> {
        let mut out = BTreeMap::new();
        let mut change = |name: &str, new: String| {
            if zip.text(name).is_none_or(|was| was != new) {
                out.insert(name.to_owned(), new);
            }
        };
        let main = main(zip);
        let text = zip.text(&main).ok_or(DAMAGED)?;
        let xml = super::super::super::xml(&text)?;
        let links = zip.links(&main);
        // The drawings of each sheet, done with it.
        let mut drawn: HashSet<String> = HashSet::new();
        for node in xml.descendants().filter(|n| is(n, "sheet")) {
            let id = node.attributes().find(|a| a.name() == "id").map(|a| a.value()).unwrap_or_default();
            let Some((_, part)) = links.get(id).filter(|l| l.0 == "worksheet") else { continue };
            let name = node.attribute("name").unwrap_or_default();
            let own = self.of(name);
            if own.is_empty() && !self.moves() {
                continue;
            }
            let was = zip.text(part).ok_or(DAMAGED)?;
            let new = self.sheet(&was, name, book.sheets.iter().find(|s| s.part == *part))?;
            for (kind, to) in zip.links(part).values() {
                match kind.as_str() {
                    "comments" | "threadedComment" | "vmlDrawing" if !own.is_empty() => {
                        change(to, noted(&zip.text(to).ok_or(DAMAGED)?, own)?);
                    }
                    "table" => change(to, self.table(&zip.text(to).ok_or(DAMAGED)?, name)?),
                    "drawing" => {
                        let text = zip.text(to).ok_or(DAMAGED)?;
                        let xml = super::super::super::xml(&text)?;
                        let mut patches = self.drawing(&xml, name);
                        if !own.is_empty() {
                            patches.extend(anchored(&xml, own, &Sizes::of(&was)?, &Sizes::of(&new)?));
                        }
                        change(to, patched(&text, patches));
                        drawn.insert(to.clone());
                    }
                    _ => {}
                }
            }
            change(part, new);
        }
        if !self.moves() {
            return Ok(out);
        }
        // The names, those of what is printed too.
        let names: Vec<&str> = xml.descendants().filter(|n| is(n, "sheet")).filter_map(|n| n.attribute("name")).collect();
        let mut patches = vec![];
        for node in xml.descendants() {
            if is(&node, "f") {
                patches.extend(self.patch(node, "", Mode::Name));
            }
            let Some(was) = node.text().filter(|_| is(&node, "definedName")) else { continue };
            let own = node.attribute("localSheetId").and_then(|i| names.get(i.parse::<usize>().ok()?)).copied().unwrap_or("");
            if !node.attribute("name").is_some_and(|n| n.starts_with("_xlnm.")) {
                patches.extend(self.patch(node, own, Mode::Name));
                continue;
            }
            let new = self.formula(was, own, Mode::Cell);
            // Excel's own names go with their cells.
            let mut quoted = false;
            let parts = new.split(|c| {
                quoted ^= c == '\'';
                c == ',' && !quoted
            });
            let parts: Vec<&str> = parts.filter(|p| !p.ends_with(GONE)).collect();
            if parts.is_empty() && !was.ends_with(GONE) {
                patches.push((node.range(), String::new()));
            } else if new != was {
                patches.extend(retext(node, &parts.join(",")));
            }
        }
        change(&main, patched(&text, patches));
        let text = zip.text("[Content_Types].xml").ok_or(DAMAGED)?;
        let xml = super::super::super::xml(&text)?;
        for node in xml.descendants().filter(|n| n.attribute("ContentType").is_some_and(|t| DRAWN.iter().any(|d| t.ends_with(d)))) {
            let Some(name) = node.attribute("PartName").map(|n| n.trim_start_matches('/')).filter(|n| !drawn.contains(*n)) else {
                continue;
            };
            let Some(text) = zip.text(name) else { continue };
            let xml = super::super::super::xml(&text)?;
            change(name, patched(&text, self.drawing(&xml, "")));
        }
        Ok(out)
    }

    /// The formulas of a drawing or a chart.
    fn drawing(&self, xml: &roxmltree::Document, own: &str) -> Vec<Patch> {
        let mut patches = vec![];
        for node in xml.descendants().filter(Node::is_element) {
            if is(&node, "f") || is(&node, "sqref") {
                patches.extend(self.patch(node, own, Mode::Cell));
            }
            for a in node.attributes().filter(|a| matches!(a.name(), "textlink" | "cellRange")) {
                let new = self.formula(a.value(), own, Mode::Cell);
                if new != a.value() {
                    patches.push((a.range_value(), escape(&new)));
                }
            }
        }
        patches
    }

    fn table(&self, text: &str, own: &str) -> Result<String, String> {
        let xml = super::super::super::xml(text)?;
        let (table, changes) = (xml.root_element(), self.of(own));
        let was = table.attribute("ref").ok_or(DAMAGED)?;
        let new = cells_after(was, changes).ok_or(DAMAGED)?;
        let mut patches: Vec<Patch> = attribute(text, table, "ref", Some(&new)).into_iter().collect();
        for node in table.children() {
            match node.tag_name().name() {
                "autoFilter" => patches.extend(filtered(text, node, changes)),
                "sortState" => patches.extend(sorted(text, node, changes)),
                _ => {}
            }
        }
        // The formula of a column is for its cells, from the first under the heading to the last above the total.
        let count = |name: &str, usual: usize| table.attribute(name).and_then(|n| n.parse().ok()).unwrap_or(usual);
        let (head, totals) = (count("headerRowCount", 1), count("totalsRowCount", 0));
        let all = child(table, "tableColumns").into_iter().flat_map(|c| c.children()).filter(|c| is(c, "tableColumn"));
        for (i, column) in all.enumerate() {
            for node in column.children() {
                let is_total = is(&node, "totalsRowFormula");
                if !is_total && !is(&node, "calculatedColumnFormula") {
                    continue;
                }
                let cells = |all: &str| {
                    let [rows, (first, _)] = bounds(all);
                    let rows = if is_total { (rows.1, rows.1) } else { (rows.0 + head, rows.1.saturating_sub(totals)) };
                    [rows, (first + i, first + i)]
                };
                patches.extend(node.text().and_then(|f| retext(node, &self.formula_along(f, own, was, cells))));
            }
        }
        Ok(patched(text, patches))
    }

    /// A sheet named `own`; `book` has it, unless it is hidden.
    fn sheet(&self, text: &str, own: &str, book: Option<&Sheet>) -> Result<String, String> {
        let xml = super::super::super::xml(text)?;
        let root = xml.root_element();
        let data = child(root, "sheetData").ok_or(DAMAGED)?;
        let changes = self.of(own);
        let mut patches = self.data(text, data, own, book)?;
        let cols = child(root, "cols");
        if changes.iter().any(|c| c.is_on(Axis::Column)) {
            let new = columns(text, cols, changes, prefix(text, data));
            let at = data.range().start;
            patches.push((cols.map_or(at..at, |c| c.range()), new));
        }
        for node in root.children() {
            match node.tag_name().name() {
                "dimension" => {
                    let new = node.attribute("ref").and_then(|r| cells_after(r, changes));
                    patches.extend(attribute(text, node, "ref", Some(new.as_deref().unwrap_or("A1"))));
                }
                "sheetViews" => node.children().filter(|n| is(n, "sheetView")).for_each(|v| patches.extend(viewed(text, v, changes))),
                "mergeCells" | "hyperlinks" => patches.extend(listed(text, node, "ref", changes, |_, _, _| {})),
                "ignoredErrors" | "protectedRanges" => patches.extend(listed(text, node, "sqref", changes, |_, _, _| {})),
                "dataValidations" => patches.extend(listed(text, node, "sqref", changes, |item, cells, patches| {
                    let formulas = item.children().filter(|n| is(n, "formula1") || is(n, "formula2"));
                    patches.extend(formulas.filter_map(|n| retext(n, &self.formula_along(n.text()?, own, cells, bounds))));
                })),
                "conditionalFormatting" => {
                    let Some(was) = node.attribute("sqref") else { continue };
                    let Some(new) = cells_after(was, changes) else {
                        patches.push((node.range(), String::new()));
                        continue;
                    };
                    patches.extend(attribute(text, node, "sqref", Some(&new)));
                    patches.extend(self.rules(node, own, was));
                }
                "autoFilter" => patches.extend(filtered(text, node, changes)),
                "sortState" => patches.extend(sorted(text, node, changes)),
                "rowBreaks" => patches.extend(broken(text, node, Axis::Row, changes)),
                "colBreaks" => patches.extend(broken(text, node, Axis::Column, changes)),
                "extLst" => patches.extend(self.extended(text, node, own, changes)),
                _ => {}
            }
        }
        Ok(patched(text, patches))
    }

    /// The formulas of the rules in `node`, those written as a value too.
    fn rules(&self, node: Node, own: &str, cells: &str) -> Vec<Patch> {
        let mut patches = vec![];
        for node in node.descendants().filter(Node::is_element) {
            if is(&node, "formula") || is(&node, "f") {
                patches.extend(node.text().and_then(|f| retext(node, &self.formula_along(f, own, cells, bounds))));
            }
            for a in node.attributes().filter(|a| a.name() == "val" && is(&node, "cfvo")) {
                let new = self.formula_along(a.value(), own, cells, bounds);
                if new != a.value() {
                    patches.push((a.range_value(), escape(&new)));
                }
            }
        }
        patches
    }

    /// What came after Excel 2007: rules, lists of values and small charts in cells.
    fn extended(&self, text: &str, list: Node, own: &str, changes: &[Change]) -> Vec<Patch> {
        let mut patches = vec![];
        let mut gone: HashSet<roxmltree::NodeId> = HashSet::new();
        for item in list.descendants().filter(Node::is_element) {
            // The dates of a group of small charts.
            if let Some(dates) = child(item, "f").filter(|_| is(&item, "sparklineGroup")) {
                let new = self.formula(dates.text().unwrap_or_default(), own, Mode::Cell);
                if new.ends_with(GONE) {
                    patches.push((dates.range(), String::new()));
                    patches.extend(attribute(text, item, "dateAxis", None));
                } else {
                    patches.extend(retext(dates, &new));
                }
            }
            let Some(cells) = child(item, "sqref") else { continue };
            let was = cells.text().unwrap_or_default();
            let Some(new) = cells_after(was, changes) else {
                // With the last one goes what holds them.
                let mut node = item;
                loop {
                    gone.insert(node.id());
                    let Some(up) = node.parent().filter(|up| *up != list) else { break };
                    let is_empty = up.children().filter(Node::is_element).all(|n| gone.contains(&n.id()));
                    if !is_empty && !is(&node, "sparklines") {
                        break;
                    }
                    node = up;
                }
                continue;
            };
            patches.extend(retext(cells, &new));
            if !is(&item, "sparkline") {
                patches.extend(self.rules(item, own, was));
            } else if let Some(f) = child(item, "f") {
                let new = self.formula(f.text().unwrap_or_default(), own, Mode::Cell);
                // Without its cells, it stays there empty.
                patches.extend(if new.ends_with(GONE) { Some((f.range(), String::new())) } else { retext(f, &new) });
            }
        }
        // What is taken out takes all that is in it.
        let is_out = |n: Node| gone.contains(&n.id());
        let out: Vec<Range<usize>> =
            list.descendants().filter(|n| is_out(*n) && !n.ancestors().skip(1).any(is_out)).map(|n| n.range()).collect();
        for holder in list.descendants().filter(|n| n.has_attribute("count")) {
            let items = || holder.children().filter(Node::is_element);
            if items().any(is_out) {
                let left = items().filter(|n| !is_out(*n)).count();
                patches.extend(attribute(text, holder, "count", Some(&left.to_string())));
            }
        }
        patches.retain(|(range, _)| !out.iter().any(|o| o.start <= range.start && range.end <= o.end));
        patches.extend(out.into_iter().map(|range| (range, String::new())));
        patches
    }

    /// The rows and their cells.
    fn data(&self, text: &str, data: Node, own: &str, book: Option<&Sheet>) -> Result<Vec<Patch>, String> {
        let (x, changes) = (prefix(text, data), self.of(own));
        let is_moved = changes.iter().any(Change::moves);
        let mut patches: Vec<Patch> = vec![];
        let shared = shared(data);
        // Each formula, as it was and as it is; one written once for many cells may not be right for all of them any more.
        let mut formulas: HashMap<Place, (String, String)> = HashMap::new();
        let mut alone = is_moved;
        for (r, row) in rows(data) {
            for (c, cell) in row_cells(row) {
                let Some(f) = child(cell, "f") else { continue };
                let was = match (f.text().filter(|t| !t.is_empty()), f.attribute("si")) {
                    (Some(own), _) => own.to_owned(),
                    (None, Some(si)) => {
                        let (from, first) = shared.get(si).ok_or("Pier cannot read a formula of this book: change it in Excel")?;
                        moved(first, r as isize - from.0 as isize, c as isize - from.1 as isize)
                    }
                    _ => continue,
                };
                let new = self.formula(&was, own, Mode::Cell);
                alone |= new != was;
                formulas.insert((r, c), (was, new));
            }
        }
        // What came, in the book: only looks for now.
        let (new_rows, new_columns) = (spans(changes, Axis::Row), spans(changes, Axis::Column));
        let is_new = |all: &[Span], x: usize| span(all, x).is_some_and(|s| s.is_new);
        let mut wanted: BTreeMap<usize, (String, Vec<(usize, u32)>)> = BTreeMap::new();
        for ((r, c), look) in book.filter(|_| is_moved).iter().flat_map(|b| &b.blanks) {
            if is_new(&new_rows, *r) || is_new(&new_columns, *c) {
                wanted.entry(*r).or_default().1.push((*c, *look));
            }
        }
        let mut alike: HashMap<usize, Vec<usize>> = HashMap::new();
        for s in new_rows.iter().filter(|s| s.is_new) {
            alike.entry(s.was.unwrap_or(usize::MAX)).or_default().extend(s.from..(s.from + s.count).min(ROWS));
        }
        for (r, row) in rows(data).filter(|_| !alike.is_empty()) {
            let Some(new) = alike.get(&r) else { continue };
            let looks = row.attributes().filter(|a| !matches!(a.name(), "r" | "spans" | "hidden" | "collapsed"));
            let looks: String = looks.map(|a| format!(" {}", &text[a.range()])).collect();
            if !looks.is_empty() {
                new.iter().for_each(|r| wanted.entry(*r).or_default().0 = looks.clone());
            }
        }
        let blank = |r: usize, (c, look): &(usize, u32)| format!("<{x}c r=\"{}{}\"{}/>", column(*c), r + 1, style(*look));
        let made = |r: usize, (looks, cells): &(String, Vec<(usize, u32)>)| {
            let cells: String = cells.iter().map(|c| blank(r, c)).collect();
            format!("<{x}row r=\"{}\"{looks}>{cells}</{x}row>", r + 1)
        };
        let is_wider = changes.iter().any(|c| c.moves() && c.is_on(Axis::Column));
        for (r, row) in rows(data) {
            let Some((now, _)) = follow(changes, Axis::Row, r, r) else {
                patches.push((row.range(), String::new()));
                continue;
            };
            while let Some(before) = wanted.first_entry().filter(|e| *e.key() < now) {
                let (r, new) = before.remove_entry();
                patches.push((row.range().start..row.range().start, made(r, &new)));
            }
            let mut looks = wanted.remove(&now).unwrap_or_default().1.into_iter().peekable();
            if is_moved {
                patches.extend(attribute(text, row, "r", Some(&(now + 1).to_string())));
                patches.extend(attribute(text, row, "spans", None).filter(|_| is_wider));
            }
            for (c, cell) in row_cells(row) {
                let Some((to, _)) = follow(changes, Axis::Column, c, c) else {
                    patches.push((cell.range(), String::new()));
                    continue;
                };
                while let Some(before) = looks.next_if(|l| l.0 < to) {
                    patches.push((cell.range().start..cell.range().start, blank(now, &before)));
                }
                if is_moved {
                    patches.extend(attribute(text, cell, "r", Some(&format!("{}{}", column(to), now + 1))));
                }
                let Some((f, (_, new))) = child(cell, "f").zip(formulas.get(&(r, c))) else { continue };
                if f.attribute("t") == Some("shared") && alone {
                    let always = if is_on(&f, "ca") { " ca=\"1\"" } else { "" };
                    patches.push((f.range(), format!("<{x}f{always}>{}</{x}f>", escape(new))));
                } else if f.attribute("t") != Some("shared") {
                    patches.extend(retext(f, new));
                    if let Some(cells) = f.attribute("ref") {
                        patches.extend(attribute(text, f, "ref", Some(&cells_after(cells, changes).ok_or(DAMAGED)?)));
                    }
                }
            }
            let rest: String = looks.map(|c| blank(now, &c)).collect();
            if !rest.is_empty() {
                patches.push(append(text, row, &rest));
            }
        }
        let rest: String = wanted.iter().map(|(r, new)| made(*r, new)).collect();
        if !rest.is_empty() {
            patches.push(append(text, data, &rest));
        }
        Ok(patches)
    }
}

/// How a sheet is looked at: the rows and columns that stay in sight, the first cells in sight, those selected.
fn viewed(text: &str, view: Node, changes: &[Change]) -> Vec<Patch> {
    let mut patches = vec![];
    let name = |at: Place| format!("{}{}", column(at.1), at.0 + 1);
    let top = view.attribute("topLeftCell").and_then(place).unwrap_or((0, 0));
    let new_top = (above(changes, Axis::Row, top.0), above(changes, Axis::Column, top.1));
    if view.has_attribute("topLeftCell") {
        patches.extend(attribute(text, view, "topLeftCell", Some(&name(new_top))));
    }
    if let Some(pane) = child(view, "pane") {
        let mut least = (0, 0);
        if matches!(pane.attribute("state"), Some("frozen" | "frozenSplit")) {
            for (axis, split, least) in [(Axis::Row, "ySplit", &mut least.0), (Axis::Column, "xSplit", &mut least.1)] {
                let count = pane.attribute(split).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0) as usize;
                if count > 0 {
                    // One at least: without any, what the file says of each side would be wrong.
                    *least = above(changes, axis, axis.of(top) + count).max(axis.of(new_top) + 1);
                    patches.extend(attribute(text, pane, split, Some(&(*least - axis.of(new_top)).to_string())));
                }
            }
        }
        if let Some(at) = pane.attribute("topLeftCell").and_then(place) {
            let at = (above(changes, Axis::Row, at.0).max(least.0), above(changes, Axis::Column, at.1).max(least.1));
            patches.extend(attribute(text, pane, "topLeftCell", Some(&name(at))));
        }
    }
    for node in view.children().filter(|n| is(n, "selection")) {
        let at = node.attribute("activeCell").and_then(place).unwrap_or((0, 0));
        let at = (spot(changes, Axis::Row, at.0), spot(changes, Axis::Column, at.1));
        let was = node.attribute("sqref").unwrap_or("A1");
        let is_in = |cells: &str| bounds(cells).iter().zip([at.0, at.1]).all(|(b, x)| (b.0..=b.1).contains(&x));
        let is_whole = |new: &String| new.split_whitespace().count() == was.split_whitespace().count() && new.split_whitespace().any(is_in);
        let new = cells_after(was, changes).filter(is_whole);
        if new.is_none() {
            patches.extend(attribute(text, node, "activeCellId", None));
        }
        for (key, value) in [("activeCell", name(at)), ("sqref", new.unwrap_or_else(|| name(at)))] {
            patches.extend(attribute(text, node, key, Some(&value)).filter(|_| node.has_attribute(key) || !changes.is_empty()));
        }
    }
    patches
}

/// Where the pages end: each above its row, or left of its column.
fn broken(text: &str, node: Node, axis: Axis, changes: &[Change]) -> Vec<Patch> {
    let mut patches = vec![];
    let (mut kept, mut by_hand) = (vec![], 0);
    for brk in node.children().filter(|n| is(n, "brk")) {
        let id = brk.attribute("id").and_then(|i| i.parse().ok()).unwrap_or(0);
        // Above the first row, it ends nothing.
        let new = changes.iter().fold(id, |id, change| if id > 0 { spot(std::slice::from_ref(change), axis, id) } else { 0 });
        if new == 0 || kept.contains(&new) {
            patches.push((brk.range(), String::new()));
            continue;
        }
        kept.push(new);
        by_hand += usize::from(is_on(&brk, "man"));
        patches.extend(attribute(text, brk, "id", Some(&new.to_string())));
    }
    if kept.is_empty() {
        return vec![(node.range(), String::new())];
    }
    patches.extend(attribute(text, node, "count", Some(&kept.len().to_string())));
    patches.extend(attribute(text, node, "manualBreakCount", Some(&by_hand.to_string())));
    patches
}

#[cfg(test)]
mod tests {
    use super::super::tests::{cell, like_excel, open, put, texts};
    use super::*;

    const DATA: &str = "xl/worksheets/sheet1.xml";

    /// The book of `like_excel` with all that names cells in it: a third sheet, hidden, a filter in the second, and in the
    /// first panes, rules, lists, links, pages, a chart, a picture, a comment and small charts.
    fn rich() -> Vec<u8> {
        const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let zip = Zip::new(like_excel()).unwrap();
        let with = |name: &str, changes: &[(&str, &str)]| {
            let mut text = zip.text(name).unwrap();
            for (was, new) in changes {
                assert!(text.contains(was), "{was} in {name}");
                text = text.replacen(was, new, 1);
            }
            Some(text.into_bytes())
        };
        let rel =
            |id: usize, kind: &str, to: &str| format!(r#"<Relationship Id="rId{id}" Type="{REL}/{kind}" Target="{to}"/></Relationships>"#);
        let types = r#"<Override PartName="/xl/worksheets/sheet3.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/><Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
        let names = r#"</definedName><definedName name="_xlnm._FilterDatabase" localSheetId="1" hidden="1">'Sum up'!$A$5:$C$9</definedName><definedName name="_xlnm.Print_Area" localSheetId="0">Data!$A$1:$D$4,Data!$F$10:$G$12</definedName><definedName name="_xlnm.Print_Titles" localSheetId="0">Data!$1:$1,Data!$A:$B</definedName><definedName name="All">Data!$A$2:$D$4</definedName><definedName name="Near">Data!A1+Data!$H9</definedName></definedNames>"#;
        let anchor = |kind: &str, from: [usize; 4], to: [usize; 4], what: &str| {
            let place = |p: [usize; 4]| {
                format!(
                    "<xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff>",
                    p[0], p[1], p[2], p[3]
                )
            };
            format!(
                "<xdr:twoCellAnchor{kind}><xdr:from>{}</xdr:from><xdr:to>{}</xdr:to>{what}<xdr:clientData/></xdr:twoCellAnchor>",
                place(from),
                place(to)
            )
        };
        let drawing = format!(
            r#"{XML}<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">{}{}</xdr:wsDr>"#,
            anchor("", [1, 0, 9, 100], [3, 200, 14, 0], "<xdr:graphicFrame/>"),
            anchor(r#" editAs="oneCell""#, [5, 5, 9, 50], [6, 7, 11, 60], r#"<xdr:sp textlink="$B$3"/>"#),
        );
        let chart = format!(
            r#"{XML}<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:ser><c:cat><c:f>Data!$A$2:$A$4</c:f></c:cat><c:val><c:f>(Data!$B$2:$B$3,'Sum up'!$B$1)</c:f></c:val></c:ser></c:chartSpace>"#
        );
        let hidden = format!(
            r#"{XML}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><f t="shared" ref="A1:A2" si="0">Data!B2+B1</f><v>10</v></c></row><row r="2"><c r="A2"><f t="shared" si="0"/><v>20</v></c><c r="B2"><f>SUM(Data!A:D)</f></c></row></sheetData></worksheet>"#
        );
        let vml = r##"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:x="urn:schemas-microsoft-com:office:excel"><v:shape id="_x0000_s1025" type="#_x0000_t202"><x:ClientData ObjectType="Note"><x:Anchor>
    2, 15, 0, 2, 4, 15, 3, 16</x:Anchor><x:Row>1</x:Row><x:Column>1</x:Column></x:ClientData></v:shape></xml>"##;
        let ext = r#"<extLst><ext xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:cfRule type="expression" priority="3" id="{A}"><xm:f>'Sum up'!$B$1&gt;B10</xm:f></x14:cfRule><xm:sqref>B10:B12</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext><ext xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" uri="{05C60535-1F16-4fd2-B633-F4F36F0B64E0}"><x14:sparklineGroups xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:sparklineGroup><x14:colorSeries rgb="FF376092"/><x14:sparklines><x14:sparkline><xm:f>Data!B2:D2</xm:f><xm:sqref>H2</xm:sqref></x14:sparkline><x14:sparkline><xm:f>Data!B11:D11</xm:f><xm:sqref>H11</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst></worksheet>"#;
        let rows = r#"<row r="10" ht="30" customHeight="1"><c r="B10" s="1"><v>7</v></c><c r="C10" s="2"/><c r="E10"><f>SUM(B2:B4)</f><v>60</v></c></row><row r="11" hidden="1"><c r="B11"><v>8</v></c><c r="E11"><f>$B$10+B12+SUM(10:11)</f></c></row><row r="12"><c r="B12"><v>9</v></c><c r="E12"><f>SUM(B$10:B12)</f><v>24</v></c></row></sheetData>"#;
        let rules = r#"<conditionalFormatting sqref="B10:B12 D10:D12"><cfRule type="expression" priority="2"><formula>AND($B10&gt;B9,$F$1&gt;0)</formula></cfRule><cfRule type="colorScale" priority="4"><colorScale><cfvo type="num" val="$F$1"/><cfvo type="max"/><color rgb="FF000000"/><color rgb="FFFFFFFF"/></colorScale></cfRule></conditionalFormatting><dataValidations count="2"><dataValidation type="list" sqref="C10:C12"><formula1>$A$2:$A$4</formula1></dataValidation><dataValidation type="whole" sqref="I11"><formula1>A20</formula1><formula2>'Sum up'!$B$1</formula2></dataValidation></dataValidations><hyperlinks><hyperlink ref="A10" location="Data!A1"/><hyperlink ref="A12:B12" location="Data!A1"/></hyperlinks><pageMargins "#;
        let pages = r#"footer="0.3"/><rowBreaks count="2" manualBreakCount="2"><brk id="5" max="16383" man="1"/><brk id="11" max="16383" man="1"/></rowBreaks><ignoredErrors><ignoredError sqref="E10:E12" formula="1"/></ignoredErrors><drawing r:id="rId4"/>"#;
        let panes = r#"<sheetView tabSelected="1" workbookViewId="0"><pane xSplit="1" ySplit="2" topLeftCell="B3" activePane="bottomRight" state="frozen"/><selection pane="bottomRight" activeCell="B11" sqref="B10:C12"/></sheetView>"#;
        let filter = r#"<row r="5"><c r="A5"><v>1</v></c><c r="B5"><f>SUM(Data!B2:B4)+A5</f><v>61</v></c><c r="C5"><v>3</v></c></row><row r="6" hidden="1"><c r="C6"><v>4</v></c></row><row r="7"><c r="C7"><v>5</v></c></row></sheetData><autoFilter ref="A5:C9"><filterColumn colId="2"><filters><filter val="3"/></filters></filterColumn></autoFilter>"#;
        zip.with(&[
            ("[Content_Types].xml", with("[Content_Types].xml", &[("</Types>", types)])),
            (
                "xl/workbook.xml",
                with(
                    "xl/workbook.xml",
                    &[
                        ("</sheets>", r#"<sheet name="Hid'den" sheetId="3" state="hidden" r:id="rId6"/></sheets>"#),
                        ("</definedName></definedNames>", names),
                    ],
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                with("xl/_rels/workbook.xml.rels", &[("</Relationships>", &rel(6, "worksheet", "worksheets/sheet3.xml"))]),
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                with("xl/worksheets/_rels/sheet1.xml.rels", &[("</Relationships>", &rel(4, "drawing", "../drawings/drawing1.xml"))]),
            ),
            (
                DATA,
                with(
                    DATA,
                    &[
                        (r#"<sheetView tabSelected="1" workbookViewId="0"/>"#, panes),
                        ("</sheetData>", rows),
                        ("<pageMargins ", rules),
                        (r#"footer="0.3"/>"#, pages),
                        ("</worksheet>", ext),
                    ],
                ),
            ),
            ("xl/worksheets/sheet2.xml", with("xl/worksheets/sheet2.xml", &[("</sheetData>", filter)])),
            ("xl/worksheets/sheet3.xml", Some(hidden.into())),
            ("xl/drawings/drawing1.xml", Some(drawing.into())),
            ("xl/charts/chart1.xml", Some(chart.into())),
            ("xl/drawings/vmlDrawing1.vml", Some(vml.into())),
            (
                "xl/tables/table1.xml",
                with(
                    "xl/tables/table1.xml",
                    &[(
                        r#"name="Total"/>"#,
                        r#"name="Total"><calculatedColumnFormula>B2*$C2+Data!$F$1</calculatedColumnFormula></tableColumn>"#,
                    )],
                ),
            ),
        ])
    }

    fn finish(edit: &mut Edit) {
        assert!(!edit.work(None, Instant::now() + Duration::from_secs(60)));
    }

    /// The saved book holds what the edited one does.
    fn read_back(edit: &Edit, bytes: &[u8]) -> Vec<u8> {
        let new = edit.save(bytes).unwrap();
        let zip = Zip::new(new.clone()).unwrap();
        for name in ["[Content_Types].xml", "xl/workbook.xml", DATA, "xl/worksheets/sheet2.xml", "xl/worksheets/sheet3.xml"] {
            super::super::super::super::xml(&zip.text(name).unwrap()).unwrap();
        }
        let again = open(&new);
        for (s, (a, b)) in edit.book.sheets.iter().zip(&again.book.sheets).enumerate() {
            for r in 0..a.rows.len().max(b.rows.len()) + 3 {
                for c in 0..30 {
                    let name = format!("{}{} of {}", column(c), r + 1, a.name);
                    let [one, two] = [edit, &again].map(|e| e.book.cell((s, r, c)).cloned().unwrap_or_default());
                    assert_eq!(one.formula, two.formula, "{name}");
                    if one.state == State::Known {
                        assert_eq!((one.value, one.text), (two.value, two.text), "{name}: {:?}", one.formula);
                    }
                    assert_eq!(edit.book.look(s, (r, c)), again.book.look(s, (r, c)), "the look of {name}");
                }
            }
            let sorted = |list: &[Area]| {
                let mut list = list.to_vec();
                list.sort_unstable();
                list
            };
            let all =
                |s: &Sheet| (sorted(&s.merges), s.hidden.clone(), s.arrays.clone(), sorted(&s.heads), sorted(&s.tables), s.filters.clone());
            assert_eq!(all(a), all(b));
            assert_eq!((&a.row_looks, &a.widths, &a.fixed), (&b.row_looks, &b.widths, &b.fixed));
        }
        new
    }

    /// The parts `want` are in the file `bytes`.
    fn has(bytes: &[u8], name: &str, want: &[&str]) {
        let text = Zip::new(bytes.to_vec()).unwrap().text(name).unwrap();
        want.iter().for_each(|part| assert!(text.contains(part), "{part} in {name}:\n{text}"));
    }

    fn at(name: &str) -> Place {
        place(name).unwrap()
    }

    #[test]
    fn a_formula_goes_on_reading_its_cells() {
        let book = open(&rich()).book;
        let row = |change: fn(Axis, usize, usize) -> Change, at, count| Turns::new(&book, &[(0, change(Axis::Row, at, count))]);
        let col = |change: fn(Axis, usize, usize) -> Change, at, count| Turns::new(&book, &[(0, change(Axis::Column, at, count))]);
        let two_in = row(Change::In, 2, 2);
        let out = row(Change::Out, 2, 2);
        let column_in = col(Change::In, 1, 1);
        let column_out = col(Change::Out, 1, 2);
        for (turns, was, now) in [
            // The edges of a range: right above it it moves, right under it it stays.
            (&two_in, "SUM(A3:A5)+SUM(A1:A2)+SUM(A1:A3)", "SUM(A5:A7)+SUM(A1:A2)+SUM(A1:A5)"),
            (&two_in, "$B$3+B$3+$B3&\"B3\"&B2", "$B$5+B$5+$B5&\"B3\"&B2"),
            (&two_in, "SUM(2:5)+SUM($3:$3)+SUM(B:C)+SUM(C5:A2)", "SUM(2:7)+SUM($5:$5)+SUM(B:C)+SUM(C7:A2)"),
            (&two_in, "Data!A3+'Data'!A3:B4+Data!A3:Data!B4+dAtA!A3", "Data!A5+'Data'!A5:B6+Data!A5:B6+dAtA!A5"),
            (&two_in, "'Sum up'!A3+[1]Data!A3+'[1]Data'!A3+[1]!A3", "'Sum up'!A3+[1]Data!A3+'[1]Data'!A3+[1]!A3"),
            (&two_in, "LOG10(A3)+T[[#This Row],['[A3]]]+A3x+A3.b+1E5", "LOG10(A5)+T[[#This Row],['[A3]]]+A3x+A3.b+1E5"),
            (&two_in, "A3:INDEX(A:A,3)+#REF!+A1048576+A5:A1048576", "A5:INDEX(A:A,3)+#REF!+#REF!+A7:A1048576"),
            (&two_in, "_xlfn.XLOOKUP(A3,A1:A1048576,1:1048576)", "_xlfn.XLOOKUP(A5,A1:A1048576,1:1048576)"),
            // Some of a range goes, or all of it.
            (&out, "SUM(A1:A3)+SUM(A4:A9)+SUM(A2:A9)", "SUM(A1:A2)+SUM(A3:A7)+SUM(A2:A7)"),
            (&out, "SUM(A3:A4)+Data!$A$3+A5+SUM(3:4)+SUM(4:3)", "SUM(#REF!)+Data!#REF!+A3+SUM(#REF!)+SUM(#REF!)"),
            (&column_in, "B1+$B$1+A1+SUM(A:B)+SUM($B:$B)+SUM(1:2)+XFD1", "C1+$C$1+A1+SUM(A:C)+SUM($C:$C)+SUM(1:2)+#REF!"),
            (&column_out, "B1+SUM(A1:B2)+SUM(B:C)+SUM(C1:E1)+D$1", "#REF!+SUM(A1:A2)+SUM(#REF!)+SUM(B1:C1)+B$1"),
        ] {
            assert_eq!(turns.formula(was, "Data", Mode::Cell), now, "{was}");
        }
        assert_eq!(two_in.formula("A3+Data!A3+Data!A3:B3", "Sum up", Mode::Cell), "A3+Data!A5+Data!A5:B5");
        // Of a name, only what is fixed is a place; the rest is so far from the cell that uses it.
        assert_eq!(two_in.formula("Data!$A$3+Data!A3+Data!$A3+Data!A$3:A3", "", Mode::Name), "Data!$A$5+Data!A3+Data!$A3+Data!A$5:A3");
        // A formula for many cells.
        for (turns, cells, was, now) in [
            (&two_in, "B1:B9", "B1<>B2", "B1<>B2"),
            (&two_in, "B3:B9", "AND(B2,B3,$F$1,$F$3)", "AND(B4,B5,$F$1,$F$5)"),
            (&two_in, "C1:C2", "A3+$A$3", "A5+$A$5"),
            (&two_in, "C1", "A3:A9", "A5:A11"),
            (&out, "C1", "A3+A5", "#REF!+A3"),
            (&out, "C3:C9", "A3+$A$5", "A3+$A$3"),
            (&out, "C1 C5:C6", "SUM(C$1:C1)+C$5+$A$4", "SUM(C$1:C1)+C$3+#REF!"),
        ] {
            assert_eq!(turns.formula_along(was, "Data", cells, bounds), now, "{was} for {cells}");
        }
    }

    #[test]
    fn rows_put_in_move_all_that_names_cells() {
        let bytes = rich();
        let mut edit = open(&bytes);
        // Under row 10, tall, above row 11, hidden.
        edit.insert(0, Axis::Row, 10, 2).unwrap();
        finish(&mut edit);
        assert_eq!(cell(&edit, 0, "E13").formula.as_deref(), Some("$B$10+B14+SUM(10:13)"));
        assert_eq!(cell(&edit, 0, "E14").formula.as_deref(), Some("SUM(B$10:B14)"));
        assert_eq!((edit.book.sheets[0].is_hidden(10), edit.book.sheets[0].is_hidden(12)), (false, true));
        assert_eq!([(10, 1), (11, 2), (12, 2)].map(|at| edit.book.look(0, at)), [1, 2, 0]);
        put(&mut edit, 0, &[("B11", "100")]).unwrap();
        assert_eq!(texts(&edit, 0, "B11 E10 E14"), "100.00 €|60|124");
        let new = read_back(&edit, &bytes);
        has(
            &new,
            DATA,
            &[
                r#"<row r="11" ht="30" customHeight="1"><c r="B11" s="1"><v>100</v></c><c r="C11" s="2"/></row><row r="12" ht="30" customHeight="1"><c r="B12" s="1"/><c r="C12" s="2"/></row><row r="13" hidden="1">"#,
                r#"<pane xSplit="1" ySplit="2" topLeftCell="B3" "#,
                r#"activeCell="B13" sqref="B10:C14""#,
                r#"<conditionalFormatting sqref="B10:B14 D10:D14"><cfRule type="expression" priority="2"><formula>AND($B10&gt;B9,$F$1&gt;0)"#,
                r#"sqref="C10:C14"><formula1>$A$2:$A$4<"#,
                r#"sqref="I13"><formula1>A22</formula1>"#,
                r#"<hyperlink ref="A10" location="Data!A1"/><hyperlink ref="A14:B14" "#,
                r#"<brk id="5" max="16383" man="1"/><brk id="13" "#,
                r#"<ignoredError sqref="E10:E14""#,
                "&gt;B10</xm:f></x14:cfRule><xm:sqref>B10:B14</xm:sqref>",
                "<xm:f>Data!B2:D2</xm:f><xm:sqref>H2<",
                "<xm:f>Data!B13:D13</xm:f><xm:sqref>H13<",
                r#"<f t="array" ref="G2:G3">B2:B3*2</f>"#,
                "<f>B3*$C3</f>",
            ],
        );
        has(&new, "xl/workbook.xml", &["Data!$A$1:$D$4,Data!$F$10:$G$14<", ">Data!$1:$1,Data!$A:$B<", ">Data!A1+Data!$H9<", "$A$5:$C$9<"]);
        // The chart grows; the picture, which keeps its size, ends in the second tall row.
        has(
            &new,
            "xl/drawings/drawing1.xml",
            &[
                "<xdr:row>9</xdr:row><xdr:rowOff>100</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>200</xdr:colOff><xdr:row>16</xdr:row><xdr:rowOff>0</xdr:rowOff>",
                "<xdr:row>9</xdr:row><xdr:rowOff>50</xdr:rowOff></xdr:from><xdr:to><xdr:col>6</xdr:col><xdr:colOff>7</xdr:colOff><xdr:row>10</xdr:row><xdr:rowOff>60</xdr:rowOff>",
            ],
        );
        let zip = Zip::new(new).unwrap();
        assert!(
            zip.get("xl/calcChain.xml").is_none()
                && zip.text("xl/charts/chart1.xml") == Zip::new(bytes).unwrap().text("xl/charts/chart1.xml")
        );
    }

    #[test]
    fn rows_put_in_a_table_and_above_all_move_names_charts_and_comments() {
        let bytes = rich();
        let mut edit = open(&bytes);
        // Above the table, then in it, right under its headings.
        edit.insert(0, Axis::Row, 0, 1).unwrap();
        edit.insert(0, Axis::Row, 2, 1).unwrap();
        finish(&mut edit);
        assert_eq!(cell(&edit, 0, "D4").formula.as_deref(), Some("B4*$C4"));
        assert_eq!(cell(&edit, 1, "B1").formula.as_deref(), Some("SUM(Data!D4:D6)"));
        assert_eq!(edit.book.sheets[0].tables, [(at("A2"), at("D6"))]);
        let new = read_back(&edit, &bytes);
        has(&new, "xl/tables/table1.xml", &[r#"ref="A2:D6" totals"#, r#"<autoFilter ref="A2:D6"/>"#, ">B3*$C3+Data!$F$2<"]);
        has(&new, "xl/comments1.xml", &[r#"<comment ref="B4" "#]);
        has(&new, "xl/drawings/vmlDrawing1.vml", &["<x:Anchor>2, 15, 2, 2, 4, 15, 5, 16<", "<x:Row>3<", "<x:Column>1<"]);
        has(&new, "xl/charts/chart1.xml", &["<c:f>Data!$A$4:$A$6<", "<c:f>(Data!$B$4:$B$5,'Sum up'!$B$1)<"]);
        has(&new, "xl/drawings/drawing1.xml", &[r#"textlink="$B$5""#]);
        has(&new, "xl/worksheets/sheet3.xml", &["<f>Data!B4+B1<", "<f>Data!B5+B2<", "<f>SUM(Data!A:D)<"]);
        has(&new, "xl/workbook.xml", &[">Data!$F$2<", ">Data!$A$2:$D$6,Data!$F$12:$G$14<", ">Data!$2:$2,Data!$A:$B<", ">Data!$A$4:$D$6<"]);
        has(&new, DATA, &[r#"ySplit="4" topLeftCell="B5""#, r#"val="$F$2""#, "<formula1>$A$4:$A$6<", "<formula1>A22<"]);
    }

    #[test]
    fn columns_put_in_look_like_the_one_before() {
        let bytes = rich();
        let mut edit = open(&bytes);
        // After I, with its width and its look; then after B, but the table is there.
        edit.insert(0, Axis::Column, 9, 2).unwrap();
        assert!(edit.insert(0, Axis::Column, 2, 1).unwrap_err().contains("table"));
        edit.insert(1, Axis::Column, 1, 1).unwrap();
        edit.insert(0, Axis::Column, 0, 1).unwrap();
        finish(&mut edit);
        assert_eq!((edit.book.look(0, (20, 11)), edit.book.sheets[0].widths.get(&11)), (2, Some(&12.0)));
        assert_eq!(edit.book.sheets[1].filters, [((at("A5"), at("D9")), vec![3])]);
        assert_eq!(cell(&edit, 1, "C5").formula.as_deref(), Some("SUM(Data!C2:C4)+A5"));
        let new = read_back(&edit, &bytes);
        has(
            &new,
            DATA,
            &[
                r#"<cols><col min="10" max="12" width="12" style="2" customWidth="1"/></cols>"#,
                r#"<pane xSplit="2" ySplit="2" topLeftCell="C3""#,
            ],
        );
        has(&new, "xl/worksheets/sheet2.xml", &[r#"<autoFilter ref="A5:D9"><filterColumn colId="3">"#]);
        has(&new, "xl/charts/chart1.xml", &["(Data!$C$2:$C$3,'Sum up'!$C$1)"]);
        has(
            &new,
            "xl/drawings/drawing1.xml",
            &["<xdr:col>2</xdr:col><xdr:colOff>0<", "<xdr:col>6</xdr:col><xdr:colOff>5<", "<xdr:col>7</xdr:col><xdr:colOff>7<"],
        );
    }

    #[test]
    fn what_is_taken_out_goes_from_all_the_file() {
        let bytes = rich();
        let mut edit = open(&bytes);
        edit.remove(0, Axis::Row, 9, 3).unwrap();
        // The two columns of the array, then a row it was in.
        edit.remove(0, Axis::Column, 5, 2).unwrap();
        edit.remove(0, Axis::Row, 1, 1).unwrap();
        finish(&mut edit);
        assert_eq!(texts(&edit, 0, "B2 D2"), "20|60.00 €");
        assert_eq!(texts(&edit, 1, "B1 B5"), "90.00 €|51");
        let new = read_back(&edit, &bytes);
        has(
            &new,
            "xl/workbook.xml",
            &[r#"name="Rate">Data!#REF!<"#, r#"localSheetId="0">Data!$A$1:$D$3</definedName>"#, ">Data!$A$2:$D$3<"],
        );
        has(&new, "xl/worksheets/sheet3.xml", &["<f>Data!#REF!+B1<", "<f>Data!B2+B2<"]);
        has(&new, "xl/charts/chart1.xml", &["Data!$A$2:$A$3<", "(Data!$B$2:$B$2,"]);
        has(&new, "xl/comments1.xml", &["<commentList></commentList>"]);
        let zip = Zip::new(new).unwrap();
        assert!(!zip.text("xl/drawings/vmlDrawing1.vml").unwrap().contains("shape"));
        let sheet = zip.text(DATA).unwrap();
        for gone in ["dataValidation", "hyperlink", "ignoredError", "sparkline", "x14:", "B10", r#"<brk id="11""#] {
            assert!(!sheet.contains(gone), "{gone} in {sheet}");
        }
        assert!(
            sheet.contains(r#"<rowBreaks count="2" manualBreakCount="2"><brk id="4""#) && sheet.contains(r#"<mergeCell ref="A7:C7"/>"#),
            "{sheet}"
        );
        // Without its heading, a sheet of one print area has none.
        let mut edit = open(&bytes);
        edit.remove(0, Axis::Column, 5, 2).unwrap();
        edit.insert(0, Axis::Row, 7, 1).unwrap();
        has(&read_back(&edit, &bytes), "xl/workbook.xml", &[r#"localSheetId="0">Data!$A$1:$D$4</definedName>"#]);
    }

    #[test]
    fn a_merge_grows_and_a_gone_cell_is_an_error() {
        let bytes = rich();
        let mut edit = open(&bytes);
        edit.insert(0, Axis::Column, 9, 1).unwrap();
        put(&mut edit, 1, &[("E1", "=Data!B10*2"), ("E2", "=IFERROR(E1,5)")]).unwrap();
        // A8:C8, on row 8: one row more above it, none in it; then all but one of its columns.
        edit.insert(0, Axis::Row, 7, 1).unwrap();
        assert_eq!(edit.book.sheets[0].merges, [(at("A9"), at("C9"))]);
        put(&mut edit, 1, &[("H1", "x")]).unwrap();
        edit.remove(0, Axis::Row, 10, 1).unwrap();
        finish(&mut edit);
        assert_eq!((cell(&edit, 1, "E1").formula.as_deref(), texts(&edit, 1, "E1 E2")), (Some("Data!#REF!*2"), "#REF!|5".into()));
        read_back(&edit, &bytes);
        let zip = Zip::new(bytes).unwrap();
        let tall = zip.text(DATA).unwrap().replace(r#"ref="A8:C8""#, r#"ref="A15:C18""#);
        let bytes = zip.with(&[(DATA, Some(tall.into()))]);
        let mut edit = open(&bytes);
        edit.insert(0, Axis::Row, 16, 2).unwrap();
        assert_eq!(edit.book.sheets[0].merges, [(at("A15"), at("C20"))]);
        edit.remove(0, Axis::Row, 14, 5).unwrap();
        assert_eq!(edit.book.sheets[0].merges, [(at("A15"), at("C15"))]);
        read_back(&edit, &bytes);
    }

    #[test]
    fn what_pier_would_write_wrong_is_refused() {
        let bytes = rich();
        let mut edit = open(&bytes);
        let (rows, columns) = (Axis::Row, Axis::Column);
        for (done, why) in [
            (edit.remove(0, rows, 0, 1), "headings"),
            (edit.remove(0, rows, 1, 3), "one row at least"),
            (edit.remove(0, columns, 1, 1), "table"),
            (edit.insert(0, rows, 2, 1), "array"),
            (edit.remove(0, rows, 2, 1), "array"),
            (edit.remove(1, rows, 4, 1), "filter"),
            (edit.remove(1, columns, 2, 1), "filter"),
            (edit.insert(0, rows, ROWS, 1), "no room"),
            (edit.insert(0, rows, 5, ROWS - 5), "not empty"),
            (edit.insert(0, rows, 10, 300_000), "too big"),
            (edit.insert(0, columns, 5, COLUMNS - 3), "not empty"),
            (edit.widen(0, 0..1, 300.0), "255"),
            (edit.widen(0, 0..COLUMNS + 1, 30.0), "no such column"),
        ] {
            let said = done.unwrap_err();
            assert!(said.contains(why), "{why}: {said}");
        }
        assert!(edit.insert(0, rows, 3, 0).is_ok() && edit.widen(0, 3..3, 5.0).is_ok());
        assert!(!edit.dirty() && edit.undo().is_none());
        put(&mut edit, 0, &[("J1", "=SUM(Data:'Sum up'!A1)")]).unwrap_or_default();
        // What the sheet or the book has beside.
        let zip = Zip::new(bytes).unwrap();
        let with = |name: &str, was: &str, new: &str| {
            let text = zip.text(name).unwrap();
            assert!(text.contains(was), "{was}");
            open(&zip.with(&[(name, Some(text.replacen(was, new, 1).into()))]))
        };
        let rels = "xl/worksheets/_rels/sheet1.xml.rels";
        for (mut edit, why) in [
            (with(DATA, "</sheetData>", r#"</sheetData><sheetProtection sheet="1"/>"#), "protected"),
            (with(DATA, "</sheetData>", "</sheetData><scenarios/>"), "scenarios"),
            (with(DATA, "<drawing ", "<unheard/><drawing "), "does not know"),
            (with(DATA, r#"<f t="array" ref="G2:G3">B2:B3*2</f>"#, r#"<f t="dataTable" ref="G2:G3" r1="A1"/>"#), "what-if"),
            (with(rels, "relationships/drawing", "relationships/pivotTable"), "pivot"),
            (with("xl/drawings/vmlDrawing1.vml", r#""Note""#, r#""Button""#), "buttons"),
            (with("xl/workbook.xml", ">Data!A1+", ">SUM(Data:Sum!A1)+"), "several sheets"),
            (with("xl/worksheets/sheet3.xml", "SUM(Data!A:D)", "SUM('Data:Sum up'!A1)"), "several sheets"),
        ] {
            let said = edit.insert(0, rows, 8, 1).unwrap_err();
            assert!(said.contains(why), "{why}: {said}");
        }
        let mut cut = with(DATA, "<drawing ", "<drawing ");
        cut.book.sheets[0].cut = true;
        assert!(cut.remove(0, rows, 8, 1).unwrap_err().contains("Too big") && cut.widen(0, 0..1, 20.0).is_ok());
        assert!(!is_across("SUM(Data!A1:Data!B2)+'It''s'!A1&\"!\"") && is_across("1+Jan:Mar!B2"));
    }

    #[test]
    fn all_is_taken_back_and_made_again_among_other_changes() {
        let bytes = rich();
        let mut edit = open(&bytes);
        let all = |edit: &Edit| {
            let cells = edit.book.sheets.iter().map(|s| {
                s.rows
                    .iter()
                    .map(|r| {
                        r.iter()
                            .map(|c| (c.text.clone(), c.formula.clone(), c.look))
                            .filter(|c| *c != Default::default())
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            });
            let cells: Vec<_> = cells
                .map(|mut rows| {
                    while rows.last().is_some_and(Vec::is_empty) {
                        rows.pop();
                    }
                    rows
                })
                .collect();
            let mut widths: Vec<_> = edit.book.sheets[0].widths.clone().into_iter().collect();
            widths.sort_by_key(|w| w.0);
            (cells, widths, edit.book.sheets[0].merges.clone(), edit.book.sheets[0].hidden.clone(), edit.book.sheets[0].blanks.clone())
        };
        let mut states = vec![all(&edit)];
        let mut places = vec![];
        for step in 0..8 {
            match step {
                0 => put(&mut edit, 0, &[("B12", "1000"), ("K60", "=B12")]).unwrap(),
                1 => edit.insert(0, Axis::Row, 1, 2).unwrap(),
                2 => put(&mut edit, 0, &[("B3", "5"), ("B14", "")]).unwrap(),
                3 => edit.remove(0, Axis::Row, 11, 2).unwrap(),
                4 => edit.widen(0, 1..3, 20.5).unwrap(),
                5 => edit.insert(0, Axis::Row, 70, 5).unwrap(),
                6 => edit.remove(0, Axis::Column, 8, 1).unwrap(),
                _ => put(&mut edit, 1, &[("A9", "=Data!B4")]).unwrap(),
            }
            finish(&mut edit);
            places.push(edit.now());
            states.push(all(&edit));
            read_back(&edit, &bytes);
        }
        edit.saved();
        for (i, state) in states.iter().enumerate().rev().skip(1) {
            let (_, area) = edit.undo().unwrap();
            if i == 3 {
                assert_eq!(area, (at("A12"), at("XFD13")));
            }
            finish(&mut edit);
            assert!(edit.dirty() && all(&edit) == *state, "step {i} taken back");
            read_back(&edit, &bytes);
        }
        assert!(edit.undo().is_none());
        for state in &states[1..] {
            edit.redo().unwrap();
            finish(&mut edit);
            assert!(all(&edit) == *state);
        }
        assert!(!edit.dirty() && edit.redo().is_none());
        // Too old to be taken back, they are saved all the same.
        let (mut short, whole) = (edit.clone(), edit.save(&bytes).unwrap());
        (0..5).for_each(|_| assert!(short.forget() > 0));
        assert!(!short.dirty() && short.save(&bytes).unwrap() == whole);
        // Some taken back, saved, others made, saved again: always from the first file.
        (0..4).for_each(|_| assert!(edit.undo().is_some()));
        read_back(&edit, &bytes);
        edit.saved();
        edit.insert(0, Axis::Column, 5, 1).unwrap();
        put(&mut edit, 0, &[("F2", "=E12")]).unwrap();
        assert!(edit.dirty());
        read_back(&edit, &bytes);
    }

    #[test]
    fn a_file_without_places_or_columns_gets_them() {
        let zip = Zip::new(rich()).unwrap();
        // Another program's: names with a prefix, rows and cells without their places.
        let first = r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row><x:c s="1"><x:v>1</x:v></x:c><x:c/><x:c><x:f>A1+1</x:f></x:c></x:row><x:row/><x:row><x:c><x:v>3</x:v></x:c></x:row></x:sheetData></x:worksheet>"#;
        let bytes = zip.with(&[(DATA, Some(first.into())), ("xl/worksheets/_rels/sheet1.xml.rels", None)]);
        let mut edit = open(&bytes);
        edit.insert(0, Axis::Row, 1, 1).unwrap();
        edit.insert(0, Axis::Column, 1, 1).unwrap();
        edit.widen(0, 0..1, 9.5).unwrap();
        put(&mut edit, 0, &[("B2", "5"), ("A7", "=SUM(A1:A4)")]).unwrap();
        let new = read_back(&edit, &bytes);
        let sheet = r#"<x:cols><x:col min="1" max="1" width="9.5" customWidth="1"/></x:cols><x:sheetData><x:row r="1"><x:c r="A1" s="1"><x:v>1</x:v></x:c><x:c r="B1" s="1"/><x:c r="C1"/><x:c r="D1"><x:f>A1+1</x:f></x:c></x:row><x:row r="2"><x:c r="A2" s="1"/><x:c r="B2" s="1"><x:v>5</x:v></x:c></x:row><x:row r="3"/><x:row r="4"><x:c r="A4"><x:v>3</x:v></x:c></x:row><x:row r="7"><x:c r="A7" s="4"><x:f>SUM(A1:A4)</x:f><x:v>4</x:v></x:c></x:row></x:sheetData>"#;
        has(&new, DATA, &[sheet]);
    }

    #[test]
    fn a_width_is_written_and_nothing_else_moves() {
        let bytes = rich();
        let mut edit = open(&bytes);
        edit.widen(0, 7..10, 20.5).unwrap();
        edit.widen(0, 1..2, 0.0).unwrap();
        edit.widen(1, 0..1, 30.0).unwrap();
        // Beside a hidden column, a new one shows.
        edit.insert(1, Axis::Column, 1, 1).unwrap();
        let new = read_back(&edit, &bytes);
        has(
            &new,
            DATA,
            &[
                r#"<cols><col min="2" max="2" width="0" customWidth="1" hidden="1"/><col min="8" max="8" width="20.5" customWidth="1"/><col min="9" max="9" style="2" width="20.5" customWidth="1"/><col min="10" max="10" width="20.5" customWidth="1"/></cols>"#,
            ],
        );
        has(&new, "xl/worksheets/sheet2.xml", &[r#"<cols><col min="1" max="2" width="30" customWidth="1"/></cols><sheetData>"#]);
        assert!(edit.undo().is_some() && edit.undo() == Some((1, (at("A1"), (ROWS - 1, 0)))) && edit.book.sheets[1].widths.is_empty());
        // Only the width: the list of the formulas is still right.
        assert!(Zip::new(edit.save(&bytes).unwrap()).unwrap().get("xl/calcChain.xml").is_some());
    }

    /// Any change of a series gives a file that holds the book; every value is what it is worked out to again; and all at
    /// once, the changes make the same file as one after the other, saved and opened each time.
    #[test]
    fn series_of_changes_are_read_back() {
        let bytes = rich();
        let mut seed = 7u64;
        let mut pick = |most: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % most
        };
        let (mut made, mut refused) = (0, 0);
        for series in 0..60 {
            let mut edit = open(&bytes);
            let mut chain = bytes.clone();
            let mut undone = false;
            for _ in 0..8 {
                let mut other = open(&chain);
                let s = pick(2);
                let axis = AXES[pick(2)];
                let (x, count) = (pick(if axis == Axis::Row { 16 } else { 11 }), 1 + pick(3));
                let kind = pick(9);
                let text = match pick(6) {
                    0 => format!("=SUM(B{}:C{})", 1 + pick(6), 7 + pick(8)),
                    1 => format!("=Data!{}{}+1", column(pick(5)), 1 + pick(14)),
                    2 => format!("='Sum up'!$C${}", 1 + pick(9)),
                    3 => "31/12/2026".into(),
                    4 => String::new(),
                    _ => pick(100).to_string(),
                };
                let cell = (pick(18), pick(12));
                let act = |edit: &mut Edit| {
                    let done = match kind {
                        0..=2 => edit.insert(s, axis, x, count),
                        3..=5 => edit.remove(s, axis, x, count),
                        6 => edit.widen(s, x..x + count, 5.0 + count as f32),
                        _ => edit.put(s, [(cell, text.clone())]),
                    };
                    finish(edit);
                    done
                };
                let before = edit.clone();
                let done = act(&mut edit);
                assert_eq!(done, act(&mut other), "series {series}");
                if done.is_err() {
                    refused += 1;
                    continue;
                }
                made += 1;
                // What was not taken out is worth what it was, when only empty cells came.
                if kind < 3 {
                    for (i, sheet) in before.book.sheets.iter().enumerate() {
                        let cells = sheet
                            .rows
                            .iter()
                            .enumerate()
                            .flat_map(|(r, row)| row.iter().enumerate().map(move |(c, cell)| ((i, r, c), cell)));
                        for (at, cell) in cells.filter(|(_, cell)| cell.state == State::Known) {
                            let now = edit.book.cell(Change::In(axis, x, count).landed(s, at).unwrap());
                            assert!(now.is_none_or(|n| n.state != State::Known || n.value == cell.value), "series {series}, {at:?}");
                        }
                    }
                }
                // Worked out again from nothing, each formula gives the same.
                let mut again = edit.clone();
                let cells = again.book.sheets.iter_mut().flat_map(|s| s.rows.iter_mut().flatten());
                cells.filter(|c| c.formula.is_some() && c.state == State::Known).for_each(|c| c.state = State::Due);
                again.queue();
                finish(&mut again);
                for (a, b) in edit.book.sheets.iter().zip(&again.book.sheets) {
                    for (a, b) in a.rows.iter().flatten().zip(b.rows.iter().flatten()) {
                        assert!(
                            b.state == State::Unknown || a.value == b.value,
                            "series {series}: {:?} is {:?}, not {:?}",
                            a.formula,
                            a.value,
                            b.value
                        );
                    }
                }
                chain = other.save(&chain).unwrap();
                if pick(4) == 0 && edit.undo().is_some() {
                    if pick(3) > 0 {
                        edit.redo().unwrap();
                    } else {
                        undone = true;
                    }
                    finish(&mut edit);
                }
                read_back(&edit, &bytes);
                if undone {
                    break;
                }
            }
            if undone {
                continue;
            }
            let [one, two] = [edit.save(&bytes).unwrap(), chain].map(|b| Zip::new(b).unwrap());
            for name in [
                "xl/workbook.xml",
                "xl/tables/table1.xml",
                "xl/comments1.xml",
                "xl/drawings/vmlDrawing1.vml",
                "xl/drawings/drawing1.xml",
                "xl/charts/chart1.xml",
                "xl/worksheets/sheet3.xml",
            ] {
                assert_eq!(one.text(name), two.text(name), "series {series}, {name}");
            }
            // What goes before and after the cells of a sheet, but how it is looked at.
            for name in [DATA, "xl/worksheets/sheet2.xml"] {
                let around = |zip: &Zip| {
                    let text = zip.text(name).unwrap();
                    let cols = text.find("<cols>").map(|i| text[i..text.find("</cols>").unwrap()].to_owned());
                    (cols, text[text.find("</sheetData>").unwrap()..].to_owned())
                };
                assert_eq!(around(&one), around(&two), "series {series}, {name}");
            }
        }
        assert!(made > 200 && refused > 20, "{made} made, {refused} refused");
    }

    #[test]
    fn a_long_sheet_takes_a_row_in_a_moment() {
        // 20,000 rows of five cells, three of them formulas.
        let rows: String = (2..20_002).map(|r| format!("{r},{r},=A{r}*2,=C{r}+$B$1,=SUM(A{r}:C{r})\n")).collect();
        let bytes =
            super::super::super::super::roomy(|| make(&Look::default(), &format!("a,3,c,d,e\n{rows}"), true, "x", &mut vec![])).unwrap();
        let mut edit = open(&bytes);
        let mut timed = |what: &str, act: &mut dyn FnMut(&mut Edit)| {
            let start = Instant::now();
            act(&mut edit);
            eprintln!("{what} in {:?}", start.elapsed());
        };
        timed("a row in", &mut |e| e.insert(0, Axis::Row, 5, 1).unwrap());
        timed("a column in", &mut |e| e.insert(0, Axis::Column, 1, 1).unwrap());
        timed("a row out", &mut |e| e.remove(0, Axis::Row, 9, 1).unwrap());
        timed("taken back", &mut |e| assert!(e.undo().is_some()));
        timed("worked out", &mut finish);
        timed("saved", &mut |e| drop(e.save(&bytes).unwrap()));
        let again = open(&edit.save(&bytes).unwrap());
        assert_eq!(cell(&again, 0, "D20002").formula.as_deref(), Some("A20002*2"));
        assert_eq!(texts(&again, 0, "D20002 E20002"), "40002|40005");
    }

    #[test]
    fn the_last_rows_and_columns_are_the_end() {
        let sheet = "xl/worksheets/sheet1.xml";
        let zip = Zip::new(rich()).unwrap();
        let text = zip.text(sheet).unwrap();
        let rule = r#"<conditionalFormatting sqref="K1:K100"><cfRule type="expression" priority="1"><formula>K1=K1048576</formula></cfRule></conditionalFormatting>"#;
        let at = text.find("</sheetData>").unwrap() + "</sheetData>".len();
        let last = r#"<row r="1048575" s="1" customFormat="1"><c r="A1048575" s="1"/></row></sheetData>"#;
        let text = format!("{}{last}{rule}{}", &text[..at - "</sheetData>".len()], &text[at..]);
        let bytes = zip.with(&[(sheet, Some(text.into_bytes()))]);
        // Nothing is written past the last row Excel has.
        let mut edit = open(&bytes);
        assert!(edit.insert(0, Axis::Row, ROWS - 1, 3).is_err());
        edit.insert(0, Axis::Row, ROWS - 1, 1).unwrap();
        let new = Zip::new(edit.save(&bytes).unwrap()).unwrap().text(sheet).unwrap();
        assert!(new.contains(r#"r="1048576""#) && !new.contains(r#"r="1048577""#));
        // The cell above, all round: still the one above.
        for (is_in, row) in [(true, 50), (true, 200), (false, 50), (false, 200)] {
            let mut edit = open(&bytes);
            if is_in {
                edit.insert(0, Axis::Row, row, 1).unwrap()
            } else {
                edit.remove(0, Axis::Row, row, 1).unwrap()
            }
            let new = Zip::new(edit.save(&bytes).unwrap()).unwrap().text(sheet).unwrap();
            assert!(new.contains("<formula>K1=K1048576</formula>"), "{is_in} {row}");
        }
        // Rows put in where all the end was taken out look like the one before, in the file too.
        let bytes = rich();
        let mut edit = open(&bytes);
        edit.remove(0, Axis::Row, 4, ROWS).unwrap();
        edit.insert(0, Axis::Row, 4, 2).unwrap();
        finish(&mut edit);
        assert_ne!(edit.book.look(0, (4, 2)), 0);
        read_back(&edit, &bytes);
    }
}
