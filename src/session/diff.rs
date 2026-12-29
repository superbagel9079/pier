//! Reading unified diffs (Pi's patches and the approval previews) line by line, for coloring and counting.

/// What a line of a unified diff is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineKind {
    /// `Index:`, `===`, `---`, `+++` outside a hunk: which file.
    Header,
    /// `@@ -a,b +c,d @@`: where the next lines are.
    Hunk,
    Added,
    Removed,
    Context,
    /// Pier's own remarks in a preview, in parentheses, and `\ No newline at end of file`.
    Note,
}

/// Line counts announced by a hunk header `@@ -a,b +c,d @@` (a missing count means 1).
fn hunk_sizes(line: &str) -> Option<(usize, usize)> {
    let mut parts = line.strip_prefix("@@ ")?.split(' ');
    let size = |p: Option<&str>, sign: char| -> Option<usize> {
        let range = p?.strip_prefix(sign)?;
        range.split_once(',').map_or(Some(1), |(_, n)| n.parse().ok())
    };
    Some((size(parts.next(), '-')?, size(parts.next(), '+')?))
}

/// Kind of every line. Inside a hunk, lines are read against the counts its header announced, so a removed
/// `-- comment` (`--- comment`) or a removed `---` stays a removed line, not a file header.
pub fn classify(diff: &str) -> Vec<(LineKind, &str)> {
    let (mut old_left, mut new_left) = (0usize, 0usize);
    diff.lines()
        .map(|line| {
            let in_hunk = old_left > 0 || new_left > 0;
            let kind = if in_hunk && line.starts_with('-') {
                old_left = old_left.saturating_sub(1);
                LineKind::Removed
            } else if in_hunk && line.starts_with('+') {
                new_left = new_left.saturating_sub(1);
                LineKind::Added
            } else if in_hunk && (line.starts_with(' ') || line.is_empty()) {
                old_left = old_left.saturating_sub(1);
                new_left = new_left.saturating_sub(1);
                LineKind::Context
            } else if line.starts_with("@@") {
                (old_left, new_left) = hunk_sizes(line).unwrap_or((0, 0));
                LineKind::Hunk
            } else if line.starts_with("+++") || line.starts_with("---") || line.starts_with("Index:") || line.starts_with("===") {
                LineKind::Header
            } else if line.starts_with('(') || line.starts_with('\\') || line.starts_with('…') {
                LineKind::Note
            } else if line.starts_with('+') {
                LineKind::Added
            } else if line.starts_with('-') {
                LineKind::Removed
            } else {
                LineKind::Context
            };
            (kind, line)
        })
        .collect()
}

/// Keeps the first `max` lines of a patch and returns how many were dropped: patches stay in memory all session.
pub fn cap_lines(patch: String, max: usize) -> String {
    let total = patch.lines().count();
    if total <= max {
        return patch;
    }
    let mut kept: Vec<&str> = patch.lines().take(max).collect();
    let note = format!("… {} more lines not kept", total - max);
    kept.push(&note);
    kept.join("\n")
}

/// Lines added and removed, for a one-line summary (`+3 −1`).
pub fn counts(diff: &str) -> (usize, usize) {
    classify(diff).iter().fold((0, 0), |(a, r), (kind, _)| match kind {
        LineKind::Added => (a + 1, r),
        LineKind::Removed => (a, r + 1),
        _ => (a, r),
    })
}

/// Lines kept around each change in `unified`.
const CONTEXT: usize = 3;
/// Past this many differing lines (after the common start and end), only those between lines found once are compared.
const COMPARED_MAX: usize = 3000;

/// How to go from `a` to `b`: each piece kept (' '), removed ('-') or added ('+'). The pieces common to both ends are
/// set aside; the middle is compared by longest common subsequence, or taken as all changed when longer than `most`.
fn script<'a>(a: &[&'a str], b: &[&'a str], most: usize) -> Vec<(char, &'a str)> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let mut ops: Vec<(char, &str)> = a[..start].iter().map(|l| (' ', *l)).collect();
    if ma.len() > most || mb.len() > most {
        ops.extend(ma.iter().map(|l| ('-', *l)));
        ops.extend(mb.iter().map(|l| ('+', *l)));
    } else {
        // lcs[i][j]: longest common run of ma[i..] and mb[j..].
        let w = mb.len() + 1;
        let mut lcs = vec![0u32; (ma.len() + 1) * w];
        for i in (0..ma.len()).rev() {
            for j in (0..mb.len()).rev() {
                lcs[i * w + j] = if ma[i] == mb[j] { lcs[(i + 1) * w + j + 1] + 1 } else { lcs[(i + 1) * w + j].max(lcs[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < ma.len() || j < mb.len() {
            if i < ma.len() && j < mb.len() && ma[i] == mb[j] {
                ops.push((' ', ma[i]));
                i += 1;
                j += 1;
            } else if i < ma.len() && (j == mb.len() || lcs[(i + 1) * w + j] >= lcs[i * w + j + 1]) {
                // Removed before added, as diffs read.
                ops.push(('-', ma[i]));
                i += 1;
            } else {
                ops.push(('+', mb[j]));
                j += 1;
            }
        }
    }
    ops.extend(a[a.len() - end..].iter().map(|l| (' ', *l)));
    ops
}

/// `script` for texts of any length: one too long to be compared whole is, between the lines each has once.
fn long_script<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(char, &'a str)> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let anchors = if ma.len().max(mb.len()) > COMPARED_MAX { anchors(ma, mb) } else { vec![] };
    if anchors.is_empty() {
        return script(a, b, COMPARED_MAX);
    }
    let kept = |lines: &[&'a str]| lines.iter().map(|l| (' ', *l)).collect::<Vec<_>>();
    let mut ops = kept(&a[..start]);
    let (mut i, mut j) = (0, 0);
    for (x, y) in anchors {
        ops.extend(long_script(&ma[i..x], &mb[j..y]));
        ops.push((' ', ma[x]));
        (i, j) = (x + 1, y + 1);
    }
    ops.extend(long_script(&ma[i..], &mb[j..]));
    ops.extend(kept(&a[a.len() - end..]));
    ops
}

/// The lines found once in `a` and once in `b`, in the same order in both, as many as can be: their places.
fn anchors(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    use std::collections::HashMap;
    // How many times in each, and where.
    let mut seen: HashMap<&str, (usize, usize, usize)> = HashMap::new();
    for line in a {
        seen.entry(line).or_default().0 += 1;
    }
    for (j, line) in b.iter().enumerate() {
        if let Some(s) = seen.get_mut(line) {
            (s.1, s.2) = (s.1 + 1, j);
        }
    }
    let once: Vec<(usize, usize)> =
        a.iter().enumerate().filter_map(|(i, line)| if let (1, 1, j) = seen[line] { Some((i, j)) } else { None }).collect();
    // The longest rising run of places in `b`: `ends[n]` is the pair a run of n + 1 best ends with.
    let (mut ends, mut before): (Vec<usize>, Vec<Option<usize>>) = (vec![], vec![]);
    for (k, (_, j)) in once.iter().enumerate() {
        let n = ends.partition_point(|e| once[*e].1 < *j);
        before.push(n.checked_sub(1).map(|n| ends[n]));
        match ends.get_mut(n) {
            Some(end) => *end = k,
            None => ends.push(k),
        }
    }
    let mut out: Vec<_> = std::iter::successors(ends.last().copied(), |k| before[*k]).map(|k| once[k]).collect();
    out.reverse();
    out
}

/// `old` to `new` as a unified diff (hunks only, no file header), or "" when they are the same.
pub fn unified(old: &str, new: &str) -> String {
    let ops = long_script(&old.lines().collect::<Vec<_>>(), &new.lines().collect::<Vec<_>>());
    // Hunks: each change with CONTEXT lines around it, nearby changes merged.
    let changed: Vec<usize> = ops.iter().enumerate().filter(|(_, (k, _))| *k != ' ').map(|(i, _)| i).collect();
    let mut out = String::new();
    let mut k = 0;
    while k < changed.len() {
        let from = changed[k].saturating_sub(CONTEXT);
        let mut to = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= to + 2 * CONTEXT + 1 {
            k += 1;
            to = changed[k];
        }
        let to = (to + CONTEXT + 1).min(ops.len());
        // Line numbers where the hunk starts, in the old and in the new text.
        let old_at = ops[..from].iter().filter(|(k, _)| *k != '+').count() + 1;
        let new_at = ops[..from].iter().filter(|(k, _)| *k != '-').count() + 1;
        let old_n = ops[from..to].iter().filter(|(k, _)| *k != '+').count();
        let new_n = ops[from..to].iter().filter(|(k, _)| *k != '-').count();
        // As git: a side with nothing in it starts at 0 (a file made, or emptied).
        let (old_at, new_at) = (if old.is_empty() { 0 } else { old_at }, if new.is_empty() { 0 } else { new_at });
        out.push_str(&format!("@@ -{old_at},{old_n} +{new_at},{new_n} @@\n"));
        for (kind, line) in &ops[from..to] {
            out.push(*kind);
            out.push_str(line);
            out.push('\n');
        }
        k += 1;
    }
    out
}

/// A change of more lines than this is read as a whole: its lines are not paired.
const PAIRED_MAX: usize = 100;

/// The line that line `i` replaces, or that replaces it, in a diff whose lines are of `kind`: the first removed with the
/// first added, and so on, when as many go as come. `\ No newline at end of file` may stand between.
pub fn partner(kind: impl Fn(usize) -> Option<LineKind>, i: usize) -> Option<usize> {
    let run = |from: usize, of: LineKind| (from..=from + PAIRED_MAX).take_while(|&k| kind(k) == Some(of)).count();
    let before = |to: usize, of: LineKind| (to.saturating_sub(PAIRED_MAX + 1)..to).rev().take_while(|&k| kind(k) == Some(of)).count();
    let line = kind(i)?;
    let note = |k: usize| usize::from(kind(k) == Some(LineKind::Note));
    let (removed_end, added) = match line {
        LineKind::Removed => {
            let end = i + run(i, LineKind::Removed);
            (end, end + note(end))
        }
        LineKind::Added => {
            let start = i - before(i, LineKind::Added);
            (start - start.checked_sub(1).map_or(0, note), start)
        }
        _ => return None,
    };
    let n = run(added, LineKind::Added);
    if n > PAIRED_MAX || before(removed_end, LineKind::Removed) != n {
        return None;
    }
    let apart = n + added - removed_end;
    Some(if line == LineKind::Added { i - apart } else { i + apart })
}

/// Longer lines (in bytes) are not compared.
const LINE_MAX: usize = 2000;
/// Past this many words and signs between its first change and its last, a line is marked from one to the other: each is
/// compared with each, in the frame that shows the line.
const WORDS_MAX: usize = 150;

/// Where `old` and `new`, two versions of a line, differ: the changed words of each, as byte ranges. None when little of
/// the line is kept: all of it is new.
pub fn changed_words(old: &str, new: &str) -> [Vec<(usize, usize)>; 2] {
    if old.len().max(new.len()) > LINE_MAX {
        return Default::default();
    }
    let letters = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
    let (mut kept, mut at, mut changed) = (0, [0, 0], [vec![], vec![]]);
    for (kind, word) in script(&words(old), &words(new), WORDS_MAX) {
        if kind == ' ' {
            kept += letters(word);
            at = at.map(|x| x + word.len());
            continue;
        }
        let (side, text) = if kind == '-' { (0, old) } else { (1, new) };
        let (from, to) = (at[side], at[side] + word.len());
        at[side] = to;
        let ranges: &mut Vec<(usize, usize)> = &mut changed[side];
        match ranges.last_mut() {
            // Changed words with only a space between them read as one change.
            Some(last) if text[last.1..from].trim().is_empty() => last.1 = to,
            _ => ranges.push((from, to)),
        }
    }
    if kept * 4 < letters(old) + letters(new) { Default::default() } else { changed }
}

/// A line cut into words (letters, digits and `_`), runs of spaces, and signs one by one. Any sign past ASCII goes with
/// its word: an emoji or an accent may be made of several, drawn as one.
fn words(line: &str) -> Vec<&str> {
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' || !(c.is_ascii() || c.is_whitespace()) {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let mut out = vec![];
    let mut from = 0;
    let mut last = None;
    for (at, c) in line.char_indices() {
        if last.is_some_and(|l| l != class(c) || l == 2) {
            out.push(&line[from..at]);
            from = at;
        }
        last = Some(class(c));
    }
    out.push(&line[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(diff: &str) -> Vec<LineKind> {
        classify(diff).into_iter().map(|(k, _)| k).collect()
    }

    #[test]
    fn kinds_and_counts() {
        use LineKind::*;
        let patch = "Index: a.txt\n===================================================================\n--- a.txt\n+++ a.txt\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n\\ No newline at end of file";
        assert_eq!(kinds(patch), [Header, Header, Header, Header, Hunk, Context, Removed, Added, Context, Note]);
        assert_eq!(counts(patch), (1, 1), "the --- and +++ headers are not counted");
        assert_eq!(kinds("(approximate preview: …)"), [Note]);
        assert_eq!(kinds("… preview cut: 12 lines not shown"), [Note]);
    }

    #[test]
    fn a_replaced_line_finds_the_one_it_replaces() {
        let find = |patch: &str| {
            let kinds = kinds(patch);
            (0..kinds.len()).map(|i| partner(|k| kinds.get(k).copied(), i)).collect::<Vec<_>>()
        };
        assert_eq!(find("@@ -1,4 +1,4 @@\n a\n-b\n-c\n+B\n+C\n d"), [None, None, Some(4), Some(5), Some(2), Some(3), None]);
        let last = "@@ -1 +1 @@\n-b\n\\ No newline at end of file\n+B\n\\ No newline at end of file";
        assert_eq!(find(last), [None, Some(3), None, Some(1), None], "the last line of a file that ends without one");
        assert_eq!(find("@@ -1,2 +1,1 @@\n-b\n-c\n+B"), [None; 4], "two for one: which is which is a guess");
        let long = |n: usize| format!("@@ -1,{n} +1,{n} @@\n{}{}", "-a\n".repeat(n), "+b\n".repeat(n));
        assert_eq!(find(&long(PAIRED_MAX))[1], Some(PAIRED_MAX + 1));
        assert!(find(&long(PAIRED_MAX + 1)).iter().all(Option::is_none));
    }

    #[test]
    fn the_changed_words_of_a_line() {
        let marked = |old: &'static str, new: &'static str| {
            let [a, b] = changed_words(old, new);
            let text = |line: &'static str, r: Vec<(usize, usize)>| r.into_iter().map(|(a, b)| &line[a..b]).collect::<Vec<_>>();
            (text(old, a), text(new, b))
        };
        assert_eq!(marked("from_secs(60) // wait", "from_secs(300) // wait"), (vec!["60"], vec!["300"]));
        assert_eq!(marked("let a = f(x, y);", "let b = f(x, z);"), (vec!["a", "y"], vec!["b", "z"]), "each where it is");
        assert_eq!(marked("keep the old way here", "keep a new way here"), (vec!["the old"], vec!["a new"]), "as one");
        assert_eq!(marked("été à Paris ici", "été à Lyon ici"), (vec!["Paris"], vec!["Lyon"]));
        let (warn, tone) =
            (marked("read \u{26a0} first", "read \u{26a0}\u{fe0f} first"), marked("a \u{1f44d} b c", "a \u{1f44d}\u{1f3fd} b c"));
        assert_eq!(warn, (vec!["\u{26a0}"], vec!["\u{26a0}\u{fe0f}"]), "an emoji is not cut in two");
        assert_eq!(tone, (vec!["\u{1f44d}"], vec!["\u{1f44d}\u{1f3fd}"]));
        assert_eq!(marked("f(x)", "f(x) "), (vec![], vec![" "]), "a space at the end is seen");
        assert_eq!(marked("return None;", "log(error)?;"), (vec![], vec![]), "another line altogether");
        assert_eq!(marked("same", "same"), (vec![], vec![]));
    }

    /// A row of numbers that all change took 15 ms, several frames, when each was compared with each.
    #[test]
    fn a_long_line_with_many_changes_is_marked_as_one() {
        let row = |by: usize| (0..120).map(|i| (i * by + 1000).to_string()).collect::<Vec<_>>().join(",");
        let line = |by: usize| format!("{} [{}]", "kept ".repeat(200), row(by));
        let [old, new] = changed_words(&line(1), &line(3));
        assert_eq!((old.len(), new.len()), (1, 1));
        assert!(line(1)[..old[0].0].ends_with("[1000,"), "from the first change on");
    }

    #[test]
    fn long_patches_are_capped_and_say_so() {
        let patch: String = (0..10).map(|i| format!("+l{i}")).collect::<Vec<_>>().join("\n");
        let capped = cap_lines(patch.clone(), 4);
        assert_eq!(capped.lines().count(), 5);
        assert!(capped.ends_with("… 6 more lines not kept"));
        assert_eq!(kinds(&capped).last(), Some(&LineKind::Note));
        assert_eq!(cap_lines(patch.clone(), 10), patch);
    }

    #[test]
    fn removed_lines_that_look_like_headers_stay_removed() {
        use LineKind::*;
        // Removing a SQL comment `-- old` and a Markdown rule `---`, then a second file's header.
        let patch = "--- q.sql\n+++ q.sql\n@@ -1,3 +1,1 @@\n--- old\n----\n keep\n--- r.md\n+++ r.md\n@@ -1 +1 @@\n-a\n+b";
        assert_eq!(kinds(patch), [Header, Header, Hunk, Removed, Removed, Context, Header, Header, Hunk, Removed, Added]);
        assert_eq!(counts(patch), (1, 3));
        assert_eq!(hunk_sizes("@@ -5 +5,2 @@"), Some((1, 2)), "a missing count means one line");
    }

    #[test]
    fn unified_shows_each_change_with_its_context() {
        assert_eq!(unified("a\nb\n", "a\nb\n"), "");
        assert_eq!(unified("", "a\nb\n"), "@@ -0,0 +1,2 @@\n+a\n+b\n", "a file made");
        // Changed near both ends of a long text: all that is between them is not said to be new.
        let long = (0..20_000).map(|n| format!("row {n}")).collect::<Vec<_>>();
        let mut other = long.clone();
        (other[10], other[19_990]) = ("ten".into(), "last".into());
        other.insert(9_000, "put in".into());
        other.remove(15_000);
        assert_eq!(counts(&unified(&long.join("\n"), &other.join("\n"))), (3, 3));
        let old = (1..=20).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
        let new = old.replace("10", "ten").replace("\n20", "");
        let d = unified(&old, &new);
        assert!(d.starts_with("@@ -7,7 +7,7 @@\n 7\n 8\n 9\n-10\n+ten\n 11\n"), "{d}");
        assert!(d.contains("@@ -17,4 +17,3 @@\n 17\n 18\n 19\n-20\n"), "{d}");
        let (added, removed) = kinds(&d).iter().fold((0, 0), |(a, r), k| match k {
            LineKind::Added => (a + 1, r),
            LineKind::Removed => (a, r + 1),
            _ => (a, r),
        });
        assert_eq!((added, removed), (1, 2));
    }
}
