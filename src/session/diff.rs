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
/// Past this many differing lines (after the common start and end), the change is shown whole, not compared.
const COMPARED_MAX: usize = 3000;

/// `old` to `new` as a unified diff (hunks only, no file header), or "" when they are the same. The lines common to
/// both ends are set aside; the middle is compared by longest common subsequence.
pub fn unified(old: &str, new: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    if ma.is_empty() && mb.is_empty() {
        return String::new();
    }
    // The middle as a list of (kind, line): ' ' kept, '-' removed, '+' added.
    let mut ops: Vec<(char, &str)> = a[..start].iter().map(|l| (' ', *l)).collect();
    if ma.len() > COMPARED_MAX || mb.len() > COMPARED_MAX {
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
