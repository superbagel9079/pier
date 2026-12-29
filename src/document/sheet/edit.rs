//! A book changed by hand: what is typed is read as its writer means it, the formulas that read it are worked out again,
//! and in the file only the cells changed are written again.

use super::*;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::ops::Range;
use std::time::{Duration, Instant};

mod lines;

pub use lines::Axis;
use lines::{Change, Lines, Turns};

/// Excel's longest formula.
const FORMULA: usize = 8192;
/// A formula that reads more columns than this is left to Excel.
const WIDE: usize = 256;

// -------------------------------------------------------------------------------------------------------- what is typed

/// How this computer writes numbers and days: Excel asks Windows the same.
#[derive(Clone, Copy, Default)]
pub struct Way {
    /// 1,234 is a little more than one, not a thousand.
    pub comma: bool,
    /// 3/4 is in March, not in April.
    pub month_first: bool,
}

const WRONG: &str = "This formula is not complete, or has a mistake";

/// What is typed after `=`, as the calculator and the file want it: English names, commas between the values.
fn formula(text: &str) -> Result<String, &'static str> {
    let text = &unmarked(text.trim());
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '$');
    let quoted = |c: char| matches!(c, '"' | '\'');
    let mut words = vec![];
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let end = match c {
            c if quoted(c) => {
                let mut end = rest[1..].find(c).ok_or(WRONG)? + 2;
                while rest[end..].starts_with(c) {
                    end += rest[end + 1..].find(c).ok_or(WRONG)? + 2;
                }
                // Between `'`, the name of a sheet.
                if c == '\'' && !rest[end..].starts_with('!') {
                    return Err(WRONG);
                }
                end
            }
            c if is_word(c) => rest.find(|c| !is_word(c)).unwrap_or(rest.len()),
            c => c.len_utf8(),
        };
        at += end;
        words.push(&rest[..end]);
    }
    let points = decimals(&words);
    let mut out = String::new();
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or_default();
        if points.contains(&i) {
            out.push('.');
        } else if !word.starts_with(is_word) || word.starts_with("_xl") {
            out.push_str(word);
        } else if next == "(" {
            let upper = word.to_uppercase().replace(['É', 'È'], "E");
            out.push_str(function(&upper).map_or(&upper, |f| f.name));
        } else if matches!(word.to_uppercase().as_str(), "VRAI" | "FAUX") {
            out.push_str(if word.eq_ignore_ascii_case("vrai") { "TRUE" } else { "FALSE" });
        } else if place(word).is_some() && next != "!" {
            out.push_str(&word.to_uppercase());
        } else {
            out.push_str(word);
        }
    }
    let out = if text.contains('{') { out } else { separated(&out) };
    if out.contains(['[', '#', '@']) && tokens(&out).is_none() {
        return Err("Formulas with [ ], # or @ are written in Excel");
    }
    if out.encode_utf16().count() > FORMULA {
        return Err("A formula holds 8,192 letters at most");
    }
    if out.chars().any(|c| c.is_control() && c != '\n') || written(&out).is_none() || !is_sound(&out) {
        return Err(WRONG);
    }
    let used = tokens(&out).unwrap_or_default();
    let has = |names: &[&str]| used.iter().any(|t| matches!(t, Token::Name(n) if names.contains(&n.as_str())));
    if has(&["LET", "LAMBDA"]) {
        return Err("LET and LAMBDA can only be written in Excel");
    }
    // Inside another function it gives one value.
    if SPILLS.iter().any(|f| out.strip_prefix(f).is_some_and(|rest| rest.starts_with('('))) {
        return Err("This formula fills several cells: write it in Excel");
    }
    Ok(out)
}

/// Which `words` are commas before decimals: those of a formula written as in France, `SOMME(B2*1,5;C2)`. Pier shows
/// formulas in English, so in `ROUND(B2,1)` a comma always goes between two values.
fn decimals(words: &[&str]) -> Vec<usize> {
    if words.contains(&"{") {
        return vec![];
    }
    let digits = |i: usize| words.get(i).is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()));
    let name = |i: usize| i.checked_sub(1).map(|i| words[i].to_uppercase().replace(['É', 'È'], "E")).unwrap_or_default();
    // The functions: whether each has an English name, and a semicolon. The brackets open: the function each is in.
    let (mut functions, mut open, mut commas, mut is_french) = (vec![(false, false)], vec![0], vec![], false);
    for (i, word) in words.iter().enumerate() {
        let now = open.last().copied().unwrap_or(0);
        match *word {
            "(" => match function(&name(i)) {
                Some(f) => {
                    is_french |= f.name != name(i);
                    open.push(functions.len());
                    functions.push((f.name == name(i) && !f.french.is_empty(), false));
                }
                None => open.push(now),
            },
            ")" => drop(open.pop()),
            ";" => functions[now].1 = true,
            "," => commas.push((i, now, open.len() < 2)),
            _ => {}
        }
    }
    commas.retain(|c| functions[c.1] != (true, false));
    let between = |i: usize| i > 0 && digits(i - 1) && words.get(i + 1).is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    // Without a semicolon, a comma elsewhere says that all of them go between two values.
    let french = words.contains(&";") || is_french && commas.iter().all(|c| between(c.0)) && commas.windows(2).all(|c| c[1].0 - c[0].0 > 2);
    commas.into_iter().filter(|c| between(c.0) && (french || c.2)).map(|c| c.0).collect()
}

/// Commas for semicolons, out of quotes.
fn separated(formula: &str) -> String {
    let mut quote = None;
    let one = |c: char| {
        match quote {
            Some(q) if q == c => quote = None,
            None if matches!(c, '"' | '\'') => quote = Some(c),
            _ => {}
        }
        if quote.is_none() && c == ';' { ',' } else { c }
    };
    formula.chars().map(one).collect()
}

/// Whether Excel can read it: for a formula with a mistake it calls the whole file damaged.
pub(super) fn is_sound(formula: &str) -> bool {
    // `{1,2}` stands for one value, and holds no cell.
    let (mut bare, mut quote, mut list): (_, _, Option<String>) = (String::new(), false, None);
    for c in formula.chars() {
        quote ^= c == '"';
        match (&mut list, c) {
            (None, '{') if !quote => {
                bare.push('1');
                list = Some(String::new());
            }
            (None, c) => bare.push(c),
            (Some(_), c) if quote && c != '"' => {}
            (Some(one), ',' | ';' | '}') => {
                let one = std::mem::take(one).trim().to_uppercase();
                let is_text = one.len() > 1 && one.bytes().all(|b| b == b'"');
                if !(is_text || matches!(one.as_str(), "TRUE" | "FALSE" | "#N/A") || one.parse::<f64>().is_ok_and(f64::is_finite)) {
                    return false;
                }
                list = list.filter(|_| c != '}');
            }
            (Some(one), c) => one.push(c),
        }
    }
    let Some(tokens) = tokens(&bare).filter(|_| list.is_none()) else { return false };
    // Whether a value is wanted next; for each bracket, the function it belongs to and how many commas it has had.
    let (mut want, mut open) = (true, vec![]);
    let is_colon = |t: Option<&Token>| t == Some(&Token::Sign(":"));
    // `2` or `$2`, in `2:3`.
    let is_row = |t: Option<&Token>| match t {
        Some(Token::Number(n)) => n.fract() == 0.0 && (1.0..=ROWS as f64).contains(n),
        Some(Token::Name(n)) => n.strip_prefix('$').is_some_and(|n| n.parse().is_ok_and(|n| (1..=ROWS).contains(&n))),
        _ => false,
    };
    for (i, token) in tokens.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &tokens[i]);
        let sign = match token {
            Token::Sign(sign) => *sign,
            // Longer, only `&` can make it.
            Token::Text(t) if t.encode_utf16().count() > 255 => return false,
            // `$A` alone is no name.
            Token::Name(n) if n.contains('$') && place(n).is_none() && !is_colon(before) && !is_colon(tokens.get(i + 1)) => return false,
            _ if want => {
                want = false;
                continue;
            }
            _ => return false,
        };
        match sign {
            "(" => {
                let function = before.and_then(|t| if let Token::Name(n) = t { Some(n.as_str()) } else { None });
                // LOG10 is a cell too.
                if function.map_or(!want, |f| place(f).is_some() && f != "LOG10") {
                    return false;
                }
                open.push((function, 0));
                if open.len() > 64 {
                    return false;
                }
                want = true;
            }
            "," => {
                let Some((Some(_), commas)) = open.last_mut() else { return false };
                if want && !matches!(before, Some(Token::Sign("(" | ","))) {
                    return false;
                }
                *commas += 1;
                want = true;
            }
            ")" => {
                let Some((function, commas)) = open.pop() else { return false };
                if want && !(function.is_some() && matches!(before, Some(Token::Sign("(" | ",")))) {
                    return false;
                }
                let count = if matches!(before, Some(Token::Sign("("))) { 0 } else { commas + 1 };
                let fits = |f: &str| {
                    let Some(f) = super::function(f) else { return true };
                    // Pairs of a range and what it is asked for, after a first range or not.
                    let in_pairs = match f.name {
                        "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => count % 2 == 1,
                        "COUNTIFS" | "IFS" => count % 2 == 0,
                        _ => true,
                    };
                    in_pairs && (f.least..=f.most).contains(&count)
                };
                if !function.is_none_or(fits) {
                    return false;
                }
                want = false;
            }
            "!" => {
                let after = tokens.get(i + 1);
                let is_place = matches!(after, Some(Token::Name(_))) || is_row(after) && is_colon(tokens.get(i + 2));
                if !matches!(before, Some(Token::Name(_))) || !is_place {
                    return false;
                }
                want = true;
            }
            ":" => {
                let after = tokens.get(i + 1);
                let is_end = |t: Option<&Token>| matches!(t, Some(Token::Name(_)));
                let is_range = (is_end(before) || before == Some(&Token::Sign(")"))) && (is_end(after) || after == Some(&Token::Sign("(")));
                if is_row(before) != is_row(after) || !is_row(before) && !is_range {
                    return false;
                }
                want = true;
            }
            "%" if want => return false,
            "%" => {}
            "+" | "-" => want = true,
            _ if want => return false,
            _ => want = true,
        }
    }
    !want && open.is_empty()
}

/// The formula in `-A1*2` or `+SUM(A1:A2)`, typed without its `=`.
fn signed(text: &str) -> Option<String> {
    let formula = formula(Some(text.trim()).filter(|t| t.starts_with(['+', '-']))?).ok()?;
    let tokens = tokens(&formula)?;
    let is_call = tokens.windows(2).any(|t| matches!(t, [Token::Name(_), Token::Sign("(")]));
    (is_call || tokens.iter().any(|t| matches!(t, Token::Name(n) if place(n).is_some()))).then_some(formula)
}

/// `formula`, of a cell of the sheet `own`, once the cells `area` of the sheet `from` are in the sheet `to`, so many rows
/// and columns further, and the formula itself in the sheet `home`: what it read there, it still reads.
fn followed(formula: &str, own: &str, home: &str, (from, area): (&str, Area), (to, down, right): (&str, isize, isize)) -> String {
    let mut out = String::with_capacity(formula.len());
    let mut at = 0;
    // The sheet written before a cell, and where in `out`.
    let mut named: Option<(String, usize)> = None;
    while let Some(c) = formula[at..].chars().next() {
        let rest = &formula[at..];
        let mut end = piece(rest);
        // Of several sheets, or of another file: not followed.
        let is_far = out.ends_with([']', ':']);
        if c != '"' && rest[end..].starts_with('!') {
            let name = if c == '\'' { rest[1..end - 1].replace("\'\'", "\'") } else { rest[..end].to_owned() };
            named = Some((if is_far { "[".into() } else { name }, out.len()));
            out.push_str(&rest[..=end]);
            at += end + 1;
            continue;
        }
        let start = named.take();
        let first =
            place(&rest[..end]).filter(|_| is_word(c) && !rest[end..].starts_with(['(', '['])).filter(|_| !is_far || start.is_some());
        let Some(first) = first else {
            out.push_str(&rest[..end]);
            at += end;
            continue;
        };
        let (mut words, mut last) = (vec![&rest[..end]], first);
        if let Some(after) = rest[end..].strip_prefix(':') {
            let more = after.find(|c| !is_word(c)).unwrap_or(after.len());
            if let Some(cell) = place(&after[..more]).filter(|_| !after[more..].starts_with(['(', '!'])) {
                words.push(&after[..more]);
                last = cell;
                end += 1 + more;
            }
        }
        let sheet = start.as_ref().map_or(own, |s| s.0.as_str());
        let is_moved = sheet.to_lowercase() == from.to_lowercase() && within(&area, first) && within(&area, last);
        let now = if is_moved { to } else { sheet };
        if let Some((_, start)) = start.as_ref().filter(|_| is_moved) {
            out.truncate(*start);
        }
        if (is_moved && start.is_some()) || start.is_none() && now.to_lowercase() != home.to_lowercase() {
            let is_plain =
                now.chars().all(|c| c.is_alphanumeric() || c == '_') && now.starts_with(char::is_alphabetic) && now.chars().count() > 3;
            out.push_str(&if is_plain && place(now).is_none() { format!("{now}!") } else { format!("'{}'!", now.replace('\'', "''")) });
        }
        for (i, word) in words.into_iter().enumerate() {
            out.push_str(if i > 0 { ":" } else { "" });
            match place(word).filter(|_| is_moved) {
                Some((r, c)) => {
                    let fixed = |yes: bool| if yes { "$" } else { "" };
                    let (r, c) = (r.saturating_add_signed(down), c.saturating_add_signed(right));
                    out.push_str(&format!("{}{}{}{}", fixed(word.starts_with('$')), column(c), fixed(word[1..].contains('$')), r + 1));
                }
                None => out.push_str(word),
            }
        }
        at += end;
    }
    out
}

/// The letters of a format that say what it shows, without the words in it.
fn plain(format: &str) -> String {
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            ';' => break,
            '"' => drop(chars.by_ref().find(|c| *c == '"')),
            '[' => drop(chars.by_ref().find(|c| *c == ']')),
            '\\' | '_' | '*' => drop(chars.next()),
            c => out.push(c.to_ascii_lowercase()),
        }
    }
    out
}

fn is_date(format: &str) -> bool {
    let plain = plain(format);
    plain != "general" && (plain.contains(['y', 'd', 'h', 's']) || plain.contains('m') && !plain.contains(['0', '#']))
}

/// A day, an hour or both, with their format. The day comes before the month unless `month_first`, or there is no such day.
fn moment(text: &str, month_first: bool) -> Option<(f64, String)> {
    let digits = |t: &str, most: usize| (1..=most).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    let hour = |t: &str| {
        let upper = t.to_ascii_uppercase();
        let half = ["AM", "PM"].into_iter().find_map(|h| Some((upper.strip_suffix(h)?.trim_end().len(), h == "PM")));
        let parts: Vec<&str> = t[..half.map_or(t.len(), |h| h.0)].split([':', 'h']).collect();
        let fits = digits(parts[0], 4)
            && (if half.is_some() { 1..=3 } else { 2..=3 }).contains(&parts.len())
            && parts[1..].iter().all(|p| p.len() == 2 && digits(p, 2));
        let n: Vec<u32> = parts.iter().filter(|_| fits).filter_map(|p| p.parse().ok()).collect();
        let (first, minutes, seconds) = (n.first().copied()?, n.get(1).copied().unwrap_or(0), n.get(2).copied().unwrap_or(0));
        let hours = match half {
            Some((_, after_noon)) => first % 12 + if after_noon { 12 } else { 0 },
            None => first,
        };
        let format = match (n.len() == 3, half) {
            (false, None) => "h:mm",
            (true, None) => "h:mm:ss",
            (false, _) => "h:mm AM/PM",
            (true, _) => "h:mm:ss AM/PM",
        };
        let fits = minutes < 60 && seconds < 60 && (half.is_none() || (1..=12).contains(&first));
        fits.then(|| (f64::from(hours * 3600 + minutes * 60 + seconds) / 86400.0, format))
    };
    let day = |t: &str| {
        let by = t.chars().find(|c| !c.is_ascii_digit()).filter(|c| matches!(c, '/' | '-' | '.'))?;
        let parts: Vec<&str> = t.split(by).collect();
        if !parts.iter().all(|p| digits(p, 4)) {
            return None;
        }
        let n = |t: &str| t.parse::<u32>().unwrap_or(0);
        let in_order = |year: i64, first: u32, second: u32, month_first: bool| {
            if month_first { serial(year, first, second) } else { serial(year, second, first) }
        };
        let (a, b, year) = match parts[..] {
            // This year.
            [a, b] if by == '/' && a.len() < 3 && b.len() < 3 => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400);
                let day = in_order(civil(now as i64 + 25569).0, n(a), n(b), month_first)?;
                return Some((day, if month_first { "mm/dd" } else { "dd/mm" }));
            }
            [a, b, c] if a.len() == 4 => return Some((serial(n(a).into(), n(b), n(c))?, "yyyy-mm-dd")),
            [a, b, c] if c.len() == 4 => (a, b, n(c)),
            [a, b, c] if c.len() == 2 && by == '/' => (a, b, n(c) + if n(c) < 30 { 2000 } else { 1900 }),
            _ => return None,
        };
        [month_first, !month_first].into_iter().find_map(|month_first| {
            let day = in_order(year.into(), n(a), n(b), month_first)?;
            Some((day, if month_first { "mm/dd/yyyy" } else { "dd/mm/yyyy" }))
        })
    };
    if let Some((n, format)) = day(text) {
        return Some((n as f64, format.into()));
    }
    if let Some((n, format)) = hour(text) {
        return Some((n, if n < 1.0 { format.into() } else { "[h]:mm:ss".into() }));
    }
    let (first, last) = text.split_once(' ')?;
    let ((n, format), (part, clock)) = (day(first)?, hour(last.trim())?);
    (part < 1.0).then(|| (n as f64 + part, format!("{format} {clock}")))
}

/// The whole part and the decimals of a number written `1 234,50`, `1,234.50` or `1.234,50`; whether it has thousands.
/// `comma`: how this computer writes 1,234, which one reads as a thousand and another as a little more than one.
fn digits(text: &str, comma: bool) -> Option<(String, String, bool)> {
    let point = text.rfind([',', '.']).filter(|&i| {
        let sign = &text[i..=i];
        let other = if sign == "," { '.' } else { ',' };
        let alone = !text.contains(other) && !text.contains(char::is_whitespace);
        text.matches(sign).count() == 1 && (sign == "." || !alone || text.len() - i != 4 || text.starts_with("0,") || comma)
    });
    let (whole, cents) = point.map_or((text, ""), |i| (&text[..i], &text[i + 1..]));
    let by = |c: char| c.is_whitespace() || c == if point.is_some_and(|i| text[i..].starts_with(',')) { '.' } else { ',' };
    let groups: Vec<&str> = whole.split(by).collect();
    let is_number = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let fits = groups.iter().all(|g| is_number(g))
        && is_number(cents)
        && (groups.len() == 1 || (1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3));
    let whole = if whole.is_empty() && !cents.is_empty() { "0".into() } else { groups.concat() };
    // 007 is a word, and so is what is too long for Excel, which keeps 15 digits.
    let fits = fits && (1..=15).contains(&whole.len()) && (whole == "0" || !whole.starts_with('0'));
    fits.then(|| (whole, cents.to_owned(), groups.len() > 1))
}

/// What `text`, typed in a cell of this `format`, holds, and the format it asks for.
fn entered(text: &str, format: &str, way: Way) -> (Value, String) {
    let words = |t: &str| (Value::Text(t.to_owned()), String::new());
    let is_percent = plain(format).contains('%');
    let bare = text.trim();
    if text.is_empty() {
        return (Value::Empty, String::new());
    }
    if let Some(text) = text.strip_prefix('\'') {
        return words(text);
    }
    // Lines of one cell are no number, not even all together.
    if format == "@" || bare.contains(['\n', '\t']) {
        return words(text);
    }
    match bare.to_uppercase().as_str() {
        "TRUE" | "VRAI" => return (Value::Yes(true), String::new()),
        "FALSE" | "FAUX" => return (Value::Yes(false), String::new()),
        _ => {}
    }
    if let Some((n, format)) = moment(bare, way.month_first) {
        return (Value::Number(n), format);
    }
    // `1E+20`; not `12E5`, a name for many.
    if bare.contains(['+', '-'])
        && bare.contains(['e', 'E'])
        && bare.chars().all(|c| c.is_ascii_digit() || "eE+-.,".contains(c))
        && let Some(n) = bare.replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite())
    {
        return (Value::Number(n), String::new());
    }
    // Its signs, on either side.
    let (mut rest, mut minus, mut money, mut percent) = (bare, false, None, false);
    // `(50)`, as in accounts.
    if let Some(r) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        (rest, minus) = (r.trim(), true);
    }
    if let Some(r) = rest.strip_suffix('%') {
        (rest, percent) = (r.trim_end(), true);
    }
    for _ in 0..2 {
        if let Some(r) = rest.strip_prefix(['-', '+']).filter(|_| !minus) {
            (minus, rest) = (rest.starts_with('-'), r.trim_start());
        }
        let sign = ['€', '$', '£'].into_iter().find(|s| rest.starts_with(*s) || rest.ends_with(*s)).filter(|_| money.is_none() && !percent);
        if let Some(sign) = sign {
            money = Some(sign);
            rest = rest.strip_prefix(sign).or_else(|| rest.strip_suffix(sign)).unwrap_or(rest).trim();
        }
    }
    let Some((whole, cents, thousands)) = digits(rest, way.comma) else { return words(text) };
    let Ok(n) = format!("{}{whole}.{cents}0", if minus { "-" } else { "" }).parse::<f64>() else { return words(text) };
    let decimals = |least: usize| if cents.is_empty() { String::new() } else { format!(".{}", "0".repeat(cents.len().clamp(least, 10))) };
    let n = if percent || is_percent { n / 100.0 } else { n };
    let format = match money {
        Some('€') => format!("#,##0{}\" €\"", decimals(2)),
        Some(sign) => format!("\"{sign}\"#,##0{}", decimals(2)),
        None if percent => format!("0{}%", decimals(1)),
        None if thousands => format!("#,##0{}", decimals(1)),
        // Excel writes a long one 3.76E+12.
        None if cents.is_empty() && whole.len() > 11 => "0".into(),
        None => String::new(),
    };
    (Value::Number(n), format)
}

// -------------------------------------------------------------------------------------------------- who reads which cell

/// The rows of one column that a formula reads. `last`: the last row read by those of its half of the list.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Reads {
    from: u32,
    to: u32,
    by: At,
    last: u32,
}

/// For each column, the formulas that read it.
#[derive(Clone, Default)]
struct Readers {
    /// In order of their first row, unless false.
    columns: HashMap<(usize, usize), (Vec<Reads>, bool)>,
    /// Those with something Pier does not know: any change may be for them.
    unknown: HashSet<At>,
}

/// The cells `formula` reads; `None` if Pier cannot tell.
fn read_by(book: &Book, sheet: usize, formula: &str) -> Option<Vec<(usize, Area)>> {
    let tokens = tokens(formula)?;
    let mut out = vec![];
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        at += 1;
        let Token::Name(name) = token else {
            // `:` and `!` go with the names around them, below.
            if matches!(token, Token::Sign(":" | "!")) {
                return None;
            }
            continue;
        };
        if tokens.get(at) == Some(&Token::Sign("(")) {
            if matches!(name.to_uppercase().as_str(), "INDIRECT" | "OFFSET") {
                return None;
            }
            continue;
        }
        let (mut of, mut first) = (sheet, name);
        if tokens.get(at) == Some(&Token::Sign("!")) {
            of = book.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(name))?;
            let Some(Token::Name(cell)) = tokens.get(at + 1) else { return None };
            (first, at) = (cell, at + 2);
        }
        if matches!(first.to_uppercase().as_str(), "TRUE" | "FALSE" | GONE) {
            continue;
        }
        let mut last = first;
        if tokens.get(at) == Some(&Token::Sign(":")) {
            let Some(Token::Name(cell)) = tokens.get(at + 1) else { return None };
            (last, at) = (cell, at + 2);
        }
        let area = if last == first { place(first).map(|p| (p, p)) } else { range(first, last) };
        // `A:A`, the same letters twice.
        let area = area.or_else(|| range(first, last))?;
        if area.1.1 - area.0.1 >= WIDE {
            return None;
        }
        out.push((of, area));
    }
    Some(out)
}

/// Fills `last` in a list in order: each half's own first, its middle over both.
fn order(list: &mut [Reads]) -> u32 {
    if list.is_empty() {
        return 0;
    }
    let mid = list.len() / 2;
    let last = order(&mut list[..mid]).max(list[mid].to);
    let last = last.max(order(&mut list[mid + 1..]));
    list[mid].last = last;
    last
}

fn hits(list: &[Reads], row: u32, out: &mut Vec<At>) {
    let mid = list.len() / 2;
    let Some(one) = list.get(mid).filter(|r| r.last >= row) else { return };
    hits(&list[..mid], row, out);
    if one.from <= row {
        if one.to >= row {
            out.push(one.by);
        }
        hits(&list[mid + 1..], row, out);
    }
}

impl Readers {
    fn of_all(book: &Book) -> Self {
        let mut readers = Self::default();
        for (s, sheet) in book.sheets.iter().enumerate() {
            for (r, row) in sheet.rows.iter().enumerate() {
                for c in (0..row.len()).filter(|c| row[*c].formula.is_some()) {
                    readers.add(book, (s, r, c));
                }
            }
            // A data table: its first cell has no formula to read.
            let tables = sheet.arrays.keys().map(|&(r, c)| (s, r, c)).filter(|at| book.cell(*at).is_none_or(|c| c.formula.is_none()));
            readers.unknown.extend(tables);
        }
        readers
    }

    /// The formula of a cell is new. What it read before stays: at worst it is worked out once too often.
    fn add(&mut self, book: &Book, at: At) {
        self.unknown.remove(&at);
        let Some(formula) = book.cell(at).and_then(|c| c.formula.as_deref()) else { return };
        let Some(areas) = read_by(book, at.0, formula) else {
            self.unknown.insert(at);
            return;
        };
        for (sheet, (from, to)) in areas {
            for c in from.1..=to.1 {
                let (list, in_order) = self.columns.entry((sheet, c)).or_default();
                list.push(Reads { from: from.0 as u32, to: to.0 as u32, by: at, last: 0 });
                *in_order = false;
            }
        }
    }

    fn of(&mut self, (s, r, c): At) -> Vec<At> {
        let mut out = vec![];
        if let Some((list, in_order)) = self.columns.get_mut(&(s, c)) {
            if !*in_order {
                list.sort_unstable();
                list.dedup_by_key(|r| (r.from, r.to, r.by));
                order(list);
                *in_order = true;
            }
            hits(list, r as u32, &mut out);
        }
        out
    }
}

// ------------------------------------------------------------------------------------------------------------ the changes

impl Sheet {
    /// The look of a cell that has none of its own: that of its row, or of its column.
    fn look_under(&self, (r, c): Place) -> u32 {
        let column = || self.column_looks.iter().find(|(from, to, _)| (*from..=*to).contains(&c)).map(|l| l.2);
        self.row_looks.get(&r).copied().or_else(column).unwrap_or(0)
    }
}

impl Book {
    fn cell(&self, (s, r, c): At) -> Option<&Cell> {
        self.sheets[s].rows.get(r)?.get(c)
    }

    /// The same, made when it was not there.
    fn cell_mut(&mut self, (s, r, c): At) -> &mut Cell {
        let rows = &mut self.sheets[s].rows;
        if rows.len() <= r {
            rows.resize_with(r + 1, Vec::new);
        }
        if rows[r].len() <= c {
            rows[r].resize_with(c + 1, Cell::default);
        }
        &mut rows[r][c]
    }

    /// The look of a cell, an empty one too: its own, or that of its row or column.
    fn look(&self, s: usize, (r, c): Place) -> u32 {
        let sheet = &self.sheets[s];
        let own = self.cell((s, r, c)).filter(|c| c.value != Value::Empty || c.formula.is_some() || c.look != 0).map(|c| c.look);
        let blank = || sheet.blanks.binary_search_by_key(&(r, c), |b| b.0).ok().map(|i| sheet.blanks[i].1);
        own.or_else(blank).unwrap_or_else(|| sheet.look_under((r, c)))
    }

    fn format(&self, look: u32) -> &str {
        self.looks.get(look as usize).map_or("General", |l| l.format.as_str())
    }
}

fn within((from, to): &Area, (r, c): Place) -> bool {
    (from.0..=to.0).contains(&r) && (from.1..=to.1).contains(&c)
}

/// One change, which Ctrl+Z takes back whole: the cells as they were before. The first `typed` were written, the others
/// read them.
#[derive(Clone)]
struct Step {
    id: u64,
    typed: usize,
    /// How many of those are where the change was made: the others are formulas that follow a cell moved.
    here: usize,
    cells: Vec<(At, Cell)>,
    /// Rows or columns put in, taken out or made wider: `cells` are where they are after that.
    lines: Option<Box<Lines>>,
}

impl Step {
    /// How many cells it keeps.
    fn room(&self) -> usize {
        self.cells.len() + self.lines.as_ref().map_or(0, |l| l.room())
    }
}

/// What goes in a cell: as one types it, or copied from another, with its value and its format, which typing would not
/// give back in a cell of another kind.
#[derive(Clone)]
pub struct Held {
    pub said: String,
    copied: Option<(Value, String)>,
}

impl From<String> for Held {
    fn from(said: String) -> Self {
        Self { said, copied: None }
    }
}

/// A book and what was changed in it since it was read.
#[derive(Clone)]
pub struct Edit {
    pub book: Book,
    readers: Readers,
    /// The cells to work out again; true for a second try, once what was too deep is known.
    due: VecDeque<(At, bool)>,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The cells of the steps too old to be kept, what they did to rows and columns, and the number of the last one.
    kept: (BTreeMap<At, bool>, Vec<(usize, Change)>, u64),
    count: u64,
    /// The step that is on the disk.
    saved: u64,
    /// The looks added: which one each comes from, and its format.
    added: Vec<(u32, String)>,
    way: Way,
}

impl Edit {
    pub fn new(book: Book, way: Way) -> Self {
        Self {
            readers: Readers::of_all(&book),
            book,
            due: VecDeque::new(),
            done: vec![],
            undone: vec![],
            kept: Default::default(),
            count: 0,
            saved: 0,
            added: vec![],
            way,
        }
    }

    /// The number of the last change.
    pub fn now(&self) -> u64 {
        self.done.last().map_or(self.kept.2, |s| s.id)
    }

    pub fn dirty(&self) -> bool {
        self.now() != self.saved
    }

    pub fn saved(&mut self) {
        self.saved = self.now();
    }

    /// The cells shown as one with this one, or it alone.
    pub fn whole(&self, s: usize, at: Place) -> Area {
        self.book.sheets[s].merges.iter().find(|m| within(m, at)).copied().unwrap_or((at, at))
    }

    /// What is in a cell, as one types it.
    pub fn said(&self, s: usize, at: Place) -> String {
        let Some(cell) = self.book.cell((s, at.0, at.1)) else { return String::new() };
        if let Some(formula) = &cell.formula {
            return format!("={formula}");
        }
        let format = self.book.format(cell.look);
        match &cell.value {
            Value::Number(n) if is_date(format) => {
                let whole = n + if self.book.mac && *n >= 1.0 { 1462.0 } else { 0.0 };
                // Read again, 03/04 is what this computer makes of it: the other order is not kept.
                let day = match (plain(format).trim_start().chars().next(), self.way.month_first) {
                    (Some('d'), false) => "dd/mm/yyyy",
                    (Some('m'), true) => "mm/dd/yyyy",
                    _ => "yyyy-mm-dd",
                };
                match *n {
                    n if format.contains("[h") && (0.0..3e6).contains(&n) => date(n, "[h]:mm:ss"),
                    n if (0.0..1.0).contains(&n) => date(n, "h:mm:ss"),
                    n if !(61.0..2.9e6).contains(&n) => n.to_string(),
                    n if n.fract() == 0.0 => date(whole, day),
                    _ => date(whole, &format!("{day} hh:mm:ss")),
                }
            }
            Value::Number(n) if plain(format).contains('%') && n.abs() < 1e9 => {
                format!("{}%", format!("{:.10}", n * 100.0).trim_end_matches('0').trim_end_matches('.'))
            }
            Value::Number(n) if *n != 0.0 && !(1e-7..1e15).contains(&n.abs()) => {
                format!("{n:E}").replace('E', if n.abs() < 1.0 { "E" } else { "E+" })
            }
            // Written without it, it would be a number or a formula.
            Value::Text(t)
                if t.starts_with('\'')
                    || format != "@" && (t.starts_with('=') || entered(t, "", self.way).0 != cell.value || signed(t).is_some()) =>
            {
                format!("'{t}")
            }
            Value::Number(n) => n.to_string(),
            value => shown(value, "General", false),
        }
    }

    pub fn held(&self, s: usize, at: Place) -> Held {
        let copied = match self.book.cell((s, at.0, at.1)) {
            Some(cell) if cell.formula.is_some() => None,
            Some(cell) => Some((cell.value.clone(), self.book.format(cell.look).to_owned())),
            None => Some(Default::default()),
        };
        Held { said: self.said(s, at), copied }
    }

    /// A cell as it shows, for other programs: a number as this computer writes it, or 1,234 is read 1.234 in France.
    pub fn clip(&self, s: usize, at: Place) -> String {
        let Some(cell) = self.book.cell((s, at.0, at.1)) else { return String::new() };
        let Value::Number(n) = cell.value else { return cell.text.clone() };
        if is_date(self.book.format(cell.look)) {
            let day = n.trunc() + if self.book.mac { 1462.0 } else { 0.0 };
            let is_other = moment(&cell.text, self.way.month_first).is_some_and(|(n, _)| n >= 1.0 && n.trunc() != day);
            return if is_other { self.said(s, at) } else { cell.text.clone() };
        }
        if !self.way.comma {
            return cell.text.clone();
        }
        let letters: Vec<char> = cell.text.chars().collect();
        let between = |i: usize| i > 0 && letters[i - 1].is_ascii_digit() && letters.get(i + 1).is_some_and(char::is_ascii_digit);
        let one = |(i, c): (usize, &char)| match c {
            ',' if between(i) => None,
            '.' if between(i) => Some(','),
            c => Some(*c),
        };
        letters.iter().enumerate().filter_map(one).collect()
    }

    /// Why a cell may not be changed here.
    fn refused(&self, s: usize, at: Place) -> Option<&'static str> {
        let sheet = &self.book.sheets[s];
        if at.0 >= ROWS || at.1 >= COLUMNS {
            return Some("There is no room for it in the sheet");
        }
        if sheet.cut && at.0 >= sheet.rows.len() {
            return Some("Too big: the rows after these are in the file, Pier does not show them");
        }
        if sheet.protected && self.book.looks.get(self.book.look(s, at) as usize).is_none_or(|l| !l.unlocked) {
            return Some("This cell is locked, the sheet is protected");
        }
        if sheet.arrays.iter().any(|(from, to)| within(&(*from, *to), at)) {
            return Some("This cell belongs to an array formula: change it in Excel");
        }
        sheet.heads.iter().any(|h| within(h, at)).then_some("The headings and totals of a table are changed in Excel")
    }

    /// The look `base` with another format.
    fn look_with(&mut self, base: u32, format: String) -> u32 {
        let first = self.book.looks.len() - self.added.len();
        let new = (base, format);
        let at = self.added.iter().position(|a| *a == new).unwrap_or_else(|| {
            let look = self.book.looks.get(base as usize).cloned().unwrap_or_default();
            self.book.looks.push(CellLook { format: new.1.clone(), ..look });
            self.added.push(new);
            self.added.len() - 1
        });
        (first + at) as u32
    }

    /// `text` as a formula that this book can have.
    fn formula(&self, text: &str) -> Result<String, String> {
        let formula = formula(text)?;
        let tokens = tokens(&formula).unwrap_or_default();
        for pair in tokens.windows(2) {
            match pair {
                // Excel would look for another file.
                [Token::Name(n), Token::Sign("!")] if !self.book.names.iter().any(|s| s.to_lowercase() == n.to_lowercase()) => {
                    return Err(format!("there is no sheet named {n}"));
                }
                // One of the book's own is used in it already.
                [Token::Name(n), Token::Sign("(")] if function(n).is_none() => {
                    let call = format!("{}(", n.to_uppercase());
                    let has = |c: &Cell| c.formula.as_ref().is_some_and(|f| f.to_uppercase().contains(&call));
                    if !self.book.sheets.iter().flat_map(|s| s.rows.iter().flatten()).any(has) {
                        return Err(format!("Pier knows no function {n}: check its name, or write it in Excel"));
                    }
                }
                _ => {}
            }
        }
        Ok(formula)
    }

    /// The cell that `new` makes, written at `at`.
    fn read(&mut self, s: usize, at: Place, new: &Held) -> Result<Cell, String> {
        let mut look = self.book.look(s, at);
        let format = self.book.format(look).to_owned();
        let is_general = format.eq_ignore_ascii_case("general") || format.is_empty();
        let named = |why: String| format!("{}{}: {why}", column(at.1), at.0 + 1);
        if let Some((value, format)) = new.copied.clone() {
            if is_general && matches!(value, Value::Number(_)) && !format.eq_ignore_ascii_case("general") && format != "@" {
                look = if self.book.looks.is_empty() { look } else { self.look_with(look, format) };
            }
            let text = shown(&value, self.book.format(look), self.book.mac);
            return Ok(Cell { text, value, look, ..Default::default() });
        }
        // What a file cannot hold.
        let text: String = new.said.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        let (mut value, new) = entered(&text, &format, self.way);
        let formula = match text.trim().strip_prefix('=') {
            _ if format == "@" || !matches!(value, Value::Text(_)) => None,
            Some(typed) => Some(self.formula(typed).map_err(named)?),
            // With a mistake in it, it is words.
            None => signed(&text).filter(|f| self.formula(f).is_ok()),
        };
        if let Some(formula) = formula {
            if is_general && !self.book.looks.is_empty() {
                let day = std::cell::RefCell::new(String::new());
                let new = formula_format(&formula, |from| {
                    let format = self.book.format(self.book.look(s, from));
                    if is_date(format) {
                        *day.borrow_mut() = format.to_owned();
                        return Some("yyyy-mm-dd".into());
                    }
                    Some(if format.eq_ignore_ascii_case("general") || format == "@" { String::new() } else { format.to_owned() })
                });
                let new = if new.starts_with('y') { day.into_inner() } else { new };
                if !new.is_empty() {
                    look = self.look_with(look, new);
                }
            }
            return Ok(Cell { formula: Some(formula.into()), look, state: State::Due, ..Default::default() });
        }
        if let Value::Number(n) = &mut value
            && self.book.mac
            && (new.contains("yy") || new.starts_with("dd/mm") || new.starts_with("mm/dd"))
        {
            *n -= 1462.0;
        }
        if let Value::Text(t) = &value
            && t.encode_utf16().count() > CELL
        {
            return Err(named("a cell holds 32,767 letters at most".into()));
        }
        if is_general && !new.is_empty() {
            // shortcut: a file without styles gets none, a day or an amount stays as words; when one is seen.
            if self.book.looks.is_empty() {
                value = Value::Text(text);
            } else {
                look = self.look_with(look, new);
            }
        }
        let text = shown(&value, self.book.format(look), self.book.mac);
        Ok(Cell { text, value, look, ..Default::default() })
    }

    /// Writes in cells, as one step; nothing is changed when one of them cannot be.
    pub fn put<T: Into<Held>>(&mut self, s: usize, cells: impl IntoIterator<Item = (Place, T)>) -> Result<(), String> {
        let new = self.made_of(s, cells)?;
        let here = new.len();
        self.change(new, here);
        Ok(())
    }

    fn made_of<T: Into<Held>>(&mut self, s: usize, cells: impl IntoIterator<Item = (Place, T)>) -> Result<Vec<(At, Cell)>, String> {
        let mut new = vec![];
        for (at, held) in cells {
            let held = held.into();
            let is_value = |(value, _): &(Value, String)| {
                self.book.cell((s, at.0, at.1)).map_or(*value == Value::Empty, |c| c.formula.is_none() && c.value == *value)
            };
            if self.said(s, at) == held.said && held.copied.as_ref().is_none_or(is_value) {
                continue;
            }
            // Nothing written there would show.
            if self.whole(s, at).0 != at {
                if held.said.is_empty() {
                    continue;
                }
                return Err(format!("{}{}: this cell is under a merged one", column(at.1), at.0 + 1));
            }
            if let Some(why) = self.refused(s, at) {
                return Err(format!("{}{}: {why}", column(at.1), at.0 + 1));
            }
            new.push(((s, at.0, at.1), self.read(s, at, &held)?));
        }
        Ok(new)
    }

    /// Puts the cells cut from `area` of the sheet `from` in the sheet `s`, their first one at `to`. As in Excel, every
    /// formula that read them reads them there.
    pub fn carry(&mut self, (from, area): (usize, Area), (s, to): (usize, Place), cells: Vec<(Place, Held)>) -> Result<(), String> {
        let name = |book: &Book, s: usize| book.sheets[s].name.clone();
        let (own, home) = (name(&self.book, from), name(&self.book, s));
        let by = (home.as_str(), to.0 as isize - area.0.0 as isize, to.1 as isize - area.0.1 as isize);
        let cells = cells.into_iter().map(|(at, mut held)| {
            if let Some(formula) = held.said.strip_prefix('=').filter(|_| held.copied.is_none()) {
                held.said = format!("={}", followed(formula, &own, &home, (&own, area), by));
            }
            (at, held)
        });
        let mut new = self.made_of(s, cells)?;
        let here = new.len();
        let written: HashSet<At> = new.iter().map(|n| n.0).collect();
        for (i, sheet) in self.book.sheets.iter().enumerate() {
            for (r, row) in sheet.rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    let Some(formula) = cell.formula.as_deref().filter(|_| !written.contains(&(i, r, c))) else { continue };
                    let is_array = || sheet.arrays.contains_key(&(r, c));
                    let now = followed(formula, &sheet.name, &sheet.name, (&own, area), by);
                    // shortcut: an array formula still reads the old place, as names and charts do; when someone moves what one reads.
                    if now != formula && !is_array() {
                        let state = if cell.state == State::Unknown { State::Unknown } else { State::Due };
                        new.push(((i, r, c), Cell { formula: Some(now.into()), state, ..cell.clone() }));
                    }
                }
            }
        }
        self.change(new, here);
        Ok(())
    }

    /// Empties the cells from `from` to `to`, but those of hidden rows.
    pub fn clear(&mut self, s: usize, from: Place, to: Place) -> Result<(), String> {
        let sheet = &self.book.sheets[s];
        let rows = sheet.rows.iter().enumerate().take(to.0 + 1).skip(from.0).filter(|(r, _)| !sheet.is_hidden(*r));
        let full = |cell: &Cell| cell.value != Value::Empty || cell.formula.is_some();
        let cells: Vec<_> = rows
            .flat_map(|(r, row)| (from.1..row.len().min(to.1 + 1)).filter(move |c| full(&row[*c])).map(move |c| ((r, c), String::new())))
            .collect();
        self.put(s, cells)
    }

    fn change(&mut self, new: Vec<(At, Cell)>, here: usize) {
        if new.is_empty() {
            return;
        }
        let (typed, mut cells) = (new.len(), Vec::with_capacity(new.len()));
        let mut seen: HashSet<At> = new.iter().map(|n| n.0).collect();
        let mut next: VecDeque<At> = VecDeque::new();
        for (at, cell) in new {
            if cell.state == State::Due {
                self.due.push_back((at, false));
            }
            cells.push((at, std::mem::replace(self.book.cell_mut(at), cell)));
            self.readers.add(&self.book, at);
            next.push_back(at);
        }
        self.spread(&mut cells, &mut seen, next);
        self.push(typed, here.max(1), cells, None);
    }

    /// What reads the cells `next` is to be worked out again: each goes in `cells` as it was, but those `seen` already.
    fn spread(&mut self, cells: &mut Vec<(At, Cell)>, seen: &mut HashSet<At>, mut next: VecDeque<At>) {
        // What Pier cannot work out, any change may be for it: its value is Excel's until then. So for all an array fills.
        for &at in &self.readers.unknown {
            let to = self.book.sheets[at.0].arrays.get(&(at.1, at.2)).copied().unwrap_or((at.1, at.2));
            for of in (at.1..=to.0).flat_map(|r| (at.2..=to.1).map(move |c| (at.0, r, c))) {
                let cell = self.book.sheets[of.0].rows.get_mut(of.1).and_then(|r| r.get_mut(of.2));
                if let Some(cell) = cell.filter(|c| c.state != State::Unknown)
                    && seen.insert(of)
                {
                    cells.push((of, cell.clone()));
                    cell.state = State::Unknown;
                    next.push_back(of);
                }
            }
        }
        while let Some(at) = next.pop_front() {
            for by in self.readers.of(at) {
                self.wait(by, cells, seen, &mut next);
            }
        }
    }

    /// The formula at `by` has to be worked out again.
    fn wait(&mut self, by: At, cells: &mut Vec<(At, Cell)>, seen: &mut HashSet<At>, next: &mut VecDeque<At>) {
        // What an array fills waits for Excel, once one cell it reads has changed.
        let to = self.book.sheets[by.0].arrays.get(&(by.1, by.2)).copied().filter(|to| *to != (by.1, by.2));
        let all = to.map_or(vec![by], |to| (by.1..=to.0).flat_map(|r| (by.2..=to.1).map(move |c| (by.0, r, c))).collect());
        for of in all {
            let cell = self.book.sheets[of.0].rows.get_mut(of.1).and_then(|r| r.get_mut(of.2));
            if let Some(cell) = cell.filter(|c| to.is_some() || c.formula.is_some())
                && seen.insert(of)
            {
                cells.push((of, cell.clone()));
                cell.state = if to.is_some() { State::Unknown } else { State::Due };
                if to.is_none() {
                    self.due.push_back((of, false));
                }
                next.push_back(of);
            }
        }
    }

    /// Keeps a change just made, as one step.
    fn push(&mut self, typed: usize, here: usize, cells: Vec<(At, Cell)>, lines: Option<Box<Lines>>) {
        self.count += 1;
        self.undone.clear();
        self.done.push(Step { id: self.count, typed, here, cells, lines });
        // The oldest steps go, when they take as much room as two books.
        let mut size: usize = self.done.iter().map(Step::room).sum();
        while size > 2 * CELLS && self.done.len() > 1 {
            size -= self.forget();
        }
    }

    /// The oldest step cannot be taken back any more; the room it took.
    fn forget(&mut self) -> usize {
        let old = self.done.remove(0);
        let (cells, changes, id) = &mut self.kept;
        *id = old.id;
        if let Some(lines) = &old.lines {
            let landed = |(at, typed)| Some((lines.change.landed(lines.s, at)?, typed));
            *cells = std::mem::take(cells).into_iter().filter_map(landed).collect();
            changes.push((lines.s, lines.change.clone()));
        }
        keep(cells, &old, Some);
        old.room()
    }

    /// Puts `count` empty rows (or columns) before `at`, which look like the one before them. Every formula of the book
    /// goes on reading the cells it read.
    pub fn insert(&mut self, s: usize, axis: Axis, at: usize, count: usize) -> Result<(), String> {
        self.shape(s, Change::In(axis, at, count))
    }

    /// Takes out `count` rows (or columns) from `at`.
    pub fn remove(&mut self, s: usize, axis: Axis, at: usize, count: usize) -> Result<(), String> {
        self.shape(s, Change::Out(axis, at, count.min(axis.count().saturating_sub(at))))
    }

    /// The width of these columns, in letters as `Sheet::widths`; 0 hides them.
    pub fn widen(&mut self, s: usize, columns: Range<usize>, width: f32) -> Result<(), String> {
        self.shape(s, Change::Wide(columns, width))
    }

    fn shape(&mut self, s: usize, change: Change) -> Result<(), String> {
        if change.is_nothing() {
            return Ok(());
        }
        self.book.fits(s, &change)?;
        // The new formulas, and those to work out again. Nothing has changed yet: one may be refused.
        let (texts, wait) = self.book.formulas_after(s, &change)?;
        let mut lines = Lines { s, change, texts, ..Default::default() };
        let mut cells = vec![];
        self.book.lay(&mut lines);
        lines.swap_texts(&mut self.book);
        if lines.change.moves() {
            self.readers = Readers::of_all(&self.book);
            let (mut seen, mut next) = (HashSet::new(), VecDeque::new());
            for at in wait {
                self.wait(at, &mut cells, &mut seen, &mut next);
            }
            self.spread(&mut cells, &mut seen, next);
            self.queue();
        }
        self.push(0, 0, cells, Some(Box::new(lines)));
        Ok(())
    }

    /// The cells to work out, where they are now.
    fn queue(&mut self) {
        let sheets = self.book.sheets.iter().enumerate();
        let rows = sheets.flat_map(|(s, sheet)| sheet.rows.iter().enumerate().map(move |(r, row)| (s, r, row)));
        let cells = rows.flat_map(|(s, r, row)| row.iter().enumerate().map(move |(c, cell)| ((s, r, c), cell)));
        self.due = cells.filter(|(_, cell)| cell.state == State::Due).map(|(at, _)| (at, false)).collect();
    }

    /// Takes back the last change; the sheet and the cells it was in.
    pub fn undo(&mut self) -> Option<(usize, Area)> {
        let mut step = self.done.pop()?;
        let at = match step.lines.take() {
            Some(mut lines) => {
                self.swap_cells(&mut step);
                lines.swap_texts(&mut self.book);
                self.book.unlay(&mut lines);
                self.laid(&mut step, lines)
            }
            None => self.swap(&mut step),
        };
        self.undone.push(step);
        Some(at)
    }

    pub fn redo(&mut self) -> Option<(usize, Area)> {
        let mut step = self.undone.pop()?;
        let at = match step.lines.take() {
            Some(mut lines) => {
                self.book.lay(&mut lines);
                lines.swap_texts(&mut self.book);
                self.swap_cells(&mut step);
                self.laid(&mut step, lines)
            }
            None => self.swap(&mut step),
        };
        self.done.push(step);
        Some(at)
    }

    /// The rows and columns of a step are as they were, or as they were made.
    fn laid(&mut self, step: &mut Step, lines: Box<Lines>) -> (usize, Area) {
        if lines.change.moves() {
            self.readers = Readers::of_all(&self.book);
            self.queue();
        }
        let at = (lines.s, lines.change.area());
        step.lines = Some(lines);
        at
    }

    fn swap_cells(&mut self, step: &mut Step) {
        for (at, cell) in &mut step.cells {
            let now = self.book.cell_mut(*at);
            std::mem::swap(now, cell);
            if now.state == State::Due {
                self.due.push_back((*at, false));
            }
        }
    }

    fn swap(&mut self, step: &mut Step) -> (usize, Area) {
        self.swap_cells(step);
        let typed = step.cells[..step.typed].iter().map(|c| c.0);
        typed.clone().for_each(|at| self.readers.add(&self.book, at));
        let typed = typed.take(step.here);
        let first = step.cells[0].0;
        let wider = |(a, b): Area, at: At| ((a.0.min(at.1), a.1.min(at.2)), (b.0.max(at.1), b.1.max(at.2)));
        (first.0, typed.fold(((first.1, first.2), (first.1, first.2)), wider))
    }

    /// Works out the cells that wait for it: those in `sight` (a sheet, its rows, its columns), then the others until
    /// `until`. True when some are left.
    pub fn work(&mut self, sight: Option<(usize, Range<usize>, Range<usize>)>, until: Instant) -> bool {
        if self.due.is_empty() {
            return false;
        }
        let book = &self.book;
        let is_due = |at: &At| book.cell(*at).is_some_and(|c| c.state == State::Due);
        let seen: Vec<At> = sight
            .into_iter()
            .flat_map(|(s, rows, columns)| rows.flat_map(move |r| columns.clone().map(move |c| (s, r, c))))
            .filter(is_due)
            .collect();
        let due = &mut self.due;
        let worked = super::super::roomy(|| {
            let mut known = Known { values: HashMap::new(), left: READS };
            let mut lost = vec![];
            seen.iter().for_each(|&at| drop(value_at(book, at, &mut known, 0)));
            let mut again = false;
            while Instant::now() < until
                && let Some((at, second)) = due.pop_front()
            {
                if second && !again {
                    known.values.retain(|_, v| v.is_some());
                    again = true;
                }
                known.left = READS;
                if !is_due(&at) || value_at(book, at, &mut known, 0).is_some() {
                    continue;
                }
                if second { lost.push(at) } else { due.push_back((at, true)) }
            }
            let mut values: Vec<(At, Option<Value>)> = known.values.into_iter().filter(|(_, v)| v.is_some()).collect();
            values.extend(lost.into_iter().map(|at| (at, None)));
            Ok(values)
        });
        // Something Pier's calculator cannot stand: Excel's work.
        let worked = worked.unwrap_or_else(|_| self.due.drain(..).map(|(at, _)| (at, None)).collect());
        for (at, value) in worked {
            let Some(cell) = self.book.cell(at).filter(|c| c.state == State::Due) else { continue };
            let text = value.as_ref().map(|v| shown(v, self.book.format(cell.look), self.book.mac));
            let cell = &mut self.book.sheets[at.0].rows[at.1][at.2];
            match (value, text) {
                (Some(value), Some(text)) => (cell.value, cell.text, cell.state) = (value, text, State::Known),
                _ => {
                    cell.state = State::Unknown;
                    if cell.value == Value::Empty {
                        cell.text = format!("={}", cell.formula.as_deref().unwrap_or_default());
                    }
                }
            }
        }
        !self.due.is_empty()
    }
}

/// The cells of a step, each at the place `now` gives; true for those written, false for those that only read them.
fn keep(cells: &mut BTreeMap<At, bool>, step: &Step, now: impl Fn(At) -> Option<At>) {
    for (i, (at, _)) in step.cells.iter().enumerate() {
        if let Some(at) = now(*at) {
            *cells.entry(at).or_default() |= i < step.typed;
        }
    }
}

// ----------------------------------------------------------------------------------------------------------- in the file

/// What takes the place of some letters of a text; of none, it goes in between.
type Patch = (Range<usize>, String);

fn patched(text: &str, mut patches: Vec<Patch>) -> String {
    patches.sort_by_key(|(range, _)| (range.start, range.end));
    let mut out = String::with_capacity(text.len() + patches.iter().map(|p| p.1.len()).sum::<usize>());
    let mut at = 0;
    for (range, new) in patches {
        out.push_str(&text[at..range.start]);
        out.push_str(&new);
        at = range.end;
    }
    out + &text[at..]
}

/// The name of `node` as the file writes it: `c`, or `x:c`.
fn tag<'a>(text: &'a str, node: Node) -> &'a str {
    let rest = &text[node.range().start + 1..];
    &rest[..rest.find(|c: char| c.is_whitespace() || matches!(c, '/' | '>')).unwrap_or(rest.len())]
}

/// What comes before the names of the file's own parts: `x:`, or nothing.
fn prefix<'a>(text: &'a str, node: Node) -> &'a str {
    tag(text, node).split_inclusive(':').next().filter(|p| p.ends_with(':')).unwrap_or("")
}

/// `new` as the last thing in `node`.
fn append(text: &str, node: Node, new: &str) -> Patch {
    let Range { start, end } = node.range();
    if text[start..end].ends_with("/>") {
        return (end - 2..end, format!(">{new}</{}>", tag(text, node)));
    }
    let close = start + text[start..end].rfind("</").unwrap_or(end - start);
    (close..close, new.to_owned())
}

/// An attribute with a new value, or without it.
fn attribute(text: &str, node: Node, name: &str, value: Option<&str>) -> Option<Patch> {
    let old = node.attributes().find(|a| a.name() == name && a.namespace().is_none());
    match (old, value) {
        (Some(old), Some(value)) => (old.value() != value).then(|| (old.range_value(), value.to_owned())),
        (Some(old), None) => Some((old.range(), String::new())),
        (None, Some(value)) => {
            let at = node.range().start + 1 + tag(text, node).len();
            Some((at..at, format!(" {name}=\"{value}\"")))
        }
        (None, None) => None,
    }
}

/// The type of a value in the file, and how it is written; nothing for one that Excel has to work out.
fn stored(cell: &Cell) -> Option<(Option<&'static str>, String)> {
    if cell.state != State::Known {
        return None;
    }
    match &cell.value {
        Value::Empty => None,
        Value::Number(n) => Some((None, n.to_string())),
        Value::Yes(b) => Some((Some("b"), u8::from(*b).to_string())),
        Value::Error(e) => Some((Some("e"), escape(e))),
        Value::Text(t) => Some((Some("str"), escape(t))),
    }
}

impl Edit {
    /// The file `bytes`, as it was when the book was read, with the changes in it.
    pub fn save(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        if !self.due.is_empty() {
            let mut all = self.clone();
            // What takes longer is left to Excel.
            all.work(None, Instant::now() + Duration::from_secs(2));
            all.due.clear();
            return all.save(bytes);
        }
        super::super::roomy(|| self.written(bytes))
    }

    /// All that changed since the book was read: the cells, where they are now, and what was done to rows and columns.
    fn since(&self) -> (BTreeMap<At, bool>, Turns) {
        let mut changes = self.kept.1.clone();
        let mut counts = vec![];
        for step in &self.done {
            changes.extend(step.lines.iter().map(|l| (l.s, l.change.clone())));
            counts.push(changes.len());
        }
        let turns = |from: usize| Turns::new(&self.book, &changes[from..]);
        let (mut cells, mut last) = (BTreeMap::new(), (self.kept.1.len(), turns(self.kept.1.len())));
        for (at, typed) in &self.kept.0 {
            cells.extend(last.1.landed(*at).map(|at| (at, *typed)));
        }
        for (step, count) in self.done.iter().zip(counts) {
            if count != last.0 {
                last = (count, turns(count));
            }
            keep(&mut cells, step, |at| last.1.landed(at));
        }
        (cells, turns(0))
    }

    fn written(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        const DAMAGED: &str = "The file is damaged.";
        let zip = Zip::new(bytes.to_vec())?;
        let (cells, turns) = self.since();
        // First each part as if the rows and the columns had always been so, then the cells.
        let mut texts = if turns.is_empty() { BTreeMap::new() } else { turns.carried(&zip, &self.book)? };
        let mut sheets: BTreeMap<usize, BTreeMap<Place, bool>> = BTreeMap::new();
        for ((s, r, c), typed) in cells {
            sheets.entry(s).or_default().insert((r, c), typed);
        }
        let mut parts: Vec<(String, Option<String>)> = vec![];
        // Whether a formula came or went.
        let mut formulas = turns.moves();
        for (s, cells) in &sheets {
            let part = &self.book.sheets[*s].part;
            let text = texts.remove(part).or_else(|| zip.text(part)).ok_or(DAMAGED)?;
            let (new, other_formulas) = self.sheet(*s, &text, cells)?;
            formulas |= other_formulas;
            parts.push((part.clone(), Some(new)));
        }
        let main = main(&zip);
        let links = zip.links(&main);
        let part = |kind: &str| links.values().find(|(k, _)| k == kind).map(|(_, to)| to.clone());
        if !self.added.is_empty() {
            let name = part("styles").ok_or(DAMAGED)?;
            let new = self.styles(&zip.text(&name).ok_or(DAMAGED)?)?;
            parts.push((name, Some(new)));
        }
        let text = texts.remove(&main).or_else(|| zip.text(&main)).ok_or(DAMAGED)?;
        parts.push((main.clone(), Some(calculated_again(&text)?)));
        parts.extend(texts.into_iter().map(|(name, text)| (name, Some(text))));
        // Excel's list of the formulas, wrong now: it makes it again.
        if let Some(chain) = part("calcChain").filter(|_| formulas) {
            let (folder, file) = main.rsplit_once('/').unwrap_or(("", &main));
            let links = format!("{folder}/_rels/{file}.rels").trim_start_matches('/').to_owned();
            for (name, attribute, end) in
                [("[Content_Types].xml".to_owned(), "PartName", format!("/{chain}")), (links, "Type", "/calcChain".into())]
            {
                let text = zip.text(&name).ok_or(DAMAGED)?;
                let xml = super::super::xml(&text)?;
                let is_it = |n: &Node| n.attribute(attribute).is_some_and(|a| a.ends_with(&end));
                let new = patched(&text, xml.root_element().children().filter(is_it).map(|n| (n.range(), String::new())).collect());
                parts.push((name, Some(new)));
            }
            parts.push((chain, None));
        }
        let parts: Vec<(&str, Option<Vec<u8>>)> =
            parts.iter().map(|(n, t)| (n.as_str(), t.as_ref().map(|t| t.clone().into_bytes()))).collect();
        Ok(zip.with(&parts))
    }

    /// A sheet with its `cells` changed (true: written, false: worked out again), and whether a formula came or went.
    fn sheet(&self, s: usize, text: &str, cells: &BTreeMap<Place, bool>) -> Result<(String, bool), String> {
        let xml = super::super::xml(text)?;
        let root = xml.root_element();
        let data = child(root, "sheetData").ok_or("The file is damaged.")?;
        let x = prefix(text, data);
        let mut patches: Vec<Patch> = vec![];
        let mut formulas = cells.iter().any(|((r, c), typed)| *typed && self.book.cell((s, *r, *c)).is_some_and(|c| c.formula.is_some()));
        // Formulas written once for many cells, in a cell that is written again: the others get their own.
        let shared = shared(data);
        let mut alone: HashSet<&str> = HashSet::new();
        let mut wanted: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        cells.keys().for_each(|(r, c)| wanted.entry(*r).or_default().push(*c));
        let row_of = |r: usize, columns: &[usize]| {
            let new: String = columns.iter().map(|c| self.made((s, r, *c), x)).collect();
            if new.is_empty() { new } else { format!("<{x}row r=\"{}\">{new}</{x}row>", r + 1) }
        };
        for (r, row) in rows(data) {
            // Rows that were not there, in their place.
            while let Some(before) = wanted.first_entry().filter(|e| *e.key() < r) {
                let (r, columns) = before.remove_entry();
                patches.push((row.range().start..row.range().start, row_of(r, &columns)));
            }
            let Some(columns) = wanted.remove(&r) else { continue };
            let mut columns = columns.into_iter().peekable();
            let mut wider = false;
            for (c, node) in row_cells(row) {
                while let Some(before) = columns.next_if(|n| *n < c) {
                    patches.push((node.range().start..node.range().start, self.made((s, r, before), x)));
                    wider = true;
                }
                if columns.next_if_eq(&c).is_none() {
                    continue;
                }
                let f = child(node, "f");
                if cells[&(r, c)] {
                    if let Some(f) = f {
                        formulas = true;
                        alone.extend(f.attribute("si").filter(|si| shared.get(si).is_some_and(|(from, _)| *from == (r, c))));
                    }
                    let new = self.made((s, r, c), x);
                    let look = self.book.cell((s, r, c)).map_or(0, |c| c.look);
                    let empty = || format!("<{x}c r=\"{}{}\"{}/>", column(c), r + 1, style(look));
                    patches.push((node.range(), if new.is_empty() { empty() } else { new }));
                } else if let (Some(f), Some(cell)) = (f, self.book.cell((s, r, c))) {
                    let new = stored(cell);
                    patches.extend(attribute(text, node, "t", new.as_ref().and_then(|n| n.0)));
                    patches.extend(attribute(text, node, "vm", None));
                    let v = new.map(|(_, v)| format!("<{x}v>{v}</{x}v>")).unwrap_or_default();
                    let at = child(node, "v").map_or(f.range().end..f.range().end, |v| v.range());
                    if text[at.clone()] != v {
                        patches.push((at, v));
                    }
                }
            }
            let rest: String = columns.map(|c| self.made((s, r, c), x)).collect();
            if !rest.is_empty() {
                patches.push(append(text, row, &rest));
                wider = true;
            }
            // The columns the row goes from and to: may be left out, not wrong.
            patches.extend(attribute(text, row, "spans", None).filter(|_| wider));
        }
        let rest: String = wanted.iter().map(|(r, columns)| row_of(*r, columns)).collect();
        if !rest.is_empty() {
            patches.push(append(text, data, &rest));
        }
        if !alone.is_empty() {
            for (r, row) in rows(data) {
                for (c, node) in row_cells(row).filter(|(c, _)| cells.get(&(r, *c)) != Some(&true)) {
                    if let Some(f) = child(node, "f")
                        && let Some(si) = f.attribute("si").filter(|si| alone.contains(si))
                        && f.attribute("t") == Some("shared")
                    {
                        let (from, first) = shared[si];
                        let own = moved(first, r as isize - from.0 as isize, c as isize - from.1 as isize);
                        patches.push((f.range(), format!("<{x}f>{}</{x}f>", escape(&own))));
                    }
                }
            }
        }
        if let Some(node) = child(root, "dimension")
            && let Some((mut from, mut to)) = node.attribute("ref").and_then(area)
        {
            for (r, c) in
                cells.keys().filter(|(r, c)| self.book.cell((s, *r, *c)).is_some_and(|c| c.value != Value::Empty || c.formula.is_some()))
            {
                (from, to) = ((from.0.min(*r), from.1.min(*c)), (to.0.max(*r), to.1.max(*c)));
            }
            let name = |at: Place| format!("{}{}", column(at.1), at.0 + 1);
            let new = if from == to { name(from) } else { format!("{}:{}", name(from), name(to)) };
            patches.extend(attribute(text, node, "ref", Some(&new)));
        }
        Ok((patched(text, patches), formulas))
    }

    /// A cell as the file has it; nothing for an empty one.
    fn made(&self, at: At, x: &str) -> String {
        let Some(cell) = self.book.cell(at) else { return String::new() };
        let start = format!("<{x}c r=\"{}{}\"{}", column(at.2), at.1 + 1, style(cell.look));
        let formula = cell
            .formula
            .as_deref()
            .map(|f| format!("<{x}f>{}</{x}f>", escape(&written(f).unwrap_or_else(|| f.to_owned()))))
            .unwrap_or_default();
        match (stored(cell), &cell.value) {
            (None, _) if formula.is_empty() => String::new(),
            (None, _) => format!("{start}>{formula}</{x}c>"),
            (Some(_), Value::Text(t)) if formula.is_empty() => {
                format!("{start} t=\"inlineStr\"><{x}is><{x}t xml:space=\"preserve\">{}</{x}t></{x}is></{x}c>", escape(t))
            }
            (Some((kind, v)), _) => {
                let kind = kind.map(|k| format!(" t=\"{k}\"")).unwrap_or_default();
                format!("{start}{kind}>{formula}<{x}v>{v}</{x}v></{x}c>")
            }
        }
    }

    /// The styles with the looks added: each is the one it comes from, with another format.
    fn styles(&self, text: &str) -> Result<String, String> {
        let xml = super::super::xml(text)?;
        let root = xml.root_element();
        let looks = child(root, "cellXfs").ok_or("The file is damaged.")?;
        let x = prefix(text, looks);
        let elements = |n: Node| n.children().filter(|n| n.is_element()).count();
        let formats = child(root, "numFmts");
        let id = |n: Node| n.attribute("numFmtId").and_then(|i| i.parse::<u32>().ok());
        let mut ids: Vec<(String, u32)> =
            formats.iter().flat_map(|n| n.children()).filter_map(|n| Some((n.attribute("formatCode")?.to_owned(), id(n)?))).collect();
        let (mut new_formats, mut new_looks) = (String::new(), String::new());
        for (base, format) in &self.added {
            let known = ids.iter().find(|(f, _)| f == format).map(|f| f.1);
            let id = known.unwrap_or_else(|| {
                let id = ids.iter().map(|f| f.1 + 1).max().unwrap_or(0).max(164);
                ids.push((format.clone(), id));
                new_formats.push_str(&format!("<{x}numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", escape(format)));
                id
            });
            let old = looks.children().filter(|n| n.is_element()).nth(*base as usize).ok_or("The file is damaged.")?;
            let from = old.range().start;
            let patches = [attribute(text, old, "numFmtId", Some(&id.to_string())), attribute(text, old, "applyNumberFormat", Some("1"))];
            let patches = patches.into_iter().flatten().map(|(range, new)| (range.start - from..range.end - from, new)).collect();
            new_looks.push_str(&patched(&text[old.range()], patches));
        }
        let mut patches = vec![append(text, looks, &new_looks)];
        patches.extend(attribute(text, looks, "count", Some(&(elements(looks) + self.added.len()).to_string())));
        let count = new_formats.matches(" numFmtId=").count();
        match formats {
            _ if count == 0 => {}
            Some(node) => {
                patches.push(append(text, node, &new_formats));
                patches.extend(attribute(text, node, "count", Some(&(elements(node) + count).to_string())));
            }
            // Before all the others.
            None => {
                let at = root.first_element_child().map_or(looks.range().start, |n| n.range().start);
                patches.push((at..at, format!("<{x}numFmts count=\"{count}\">{new_formats}</{x}numFmts>")));
            }
        }
        Ok(patched(text, patches))
    }
}

fn style(look: u32) -> String {
    if look == 0 { String::new() } else { format!(" s=\"{look}\"") }
}

/// The book, asking Excel to work every formula out as it opens it.
fn calculated_again(text: &str) -> Result<String, String> {
    let xml = super::super::xml(text)?;
    let root = xml.root_element();
    if let Some(node) = child(root, "calcPr") {
        return Ok(patched(text, attribute(text, node, "fullCalcOnLoad", Some("1")).into_iter().collect()));
    }
    // Excel wants its parts in this order.
    let before = ["definedNames", "externalReferences", "functionGroups", "sheets"].iter().find_map(|name| child(root, name));
    let before = before.ok_or("The file is damaged.")?;
    let at = before.range().end;
    Ok(patched(text, vec![(at..at, format!("<{}calcPr fullCalcOnLoad=\"1\"/>", prefix(text, before)))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file as Excel writes one: shared words and formulas, a list of formulas, a table, comments, two sheets.
    pub(super) fn like_excel() -> Vec<u8> {
        const MAIN: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
        const TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
        const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let rels = |list: &[(&str, &str)]| {
            let one =
                |(i, (kind, to)): (usize, &(&str, &str))| format!(r#"<Relationship Id="rId{}" Type="{REL}/{kind}" Target="{to}"/>"#, i + 1);
            let all: String = list.iter().enumerate().map(one).collect();
            format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{all}</Relationships>"#)
        };
        let types = [
            ("workbook", "sheet.main"),
            ("worksheets/sheet1", "worksheet"),
            ("worksheets/sheet2", "worksheet"),
            ("styles", "styles"),
            ("sharedStrings", "sharedStrings"),
            ("calcChain", "calcChain"),
            ("tables/table1", "table"),
            ("comments1", "comments"),
        ];
        let types: String =
            types.iter().map(|(p, t)| format!(r#"<Override PartName="/xl/{p}.xml" ContentType="{TYPE}.{t}+xml"/>"#)).collect();
        let files = [
            (
                "[Content_Types].xml",
                format!(
                    r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/><Default Extension="png" ContentType="image/png"/>{types}</Types>"#
                ),
            ),
            ("_rels/.rels", rels(&[("officeDocument", "xl/workbook.xml")])),
            (
                "xl/workbook.xml",
                format!(
                    r#"{XML}<workbook {MAIN}><fileVersion appName="xl"/><workbookPr defaultThemeVersion="166925"/><bookViews><workbookView xWindow="0" yWindow="0"/></bookViews><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Sum up" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="Rate">Data!$F$1</definedName></definedNames><calcPr calcId="191029"/><extLst><ext uri="{{x}}"/></extLst></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                rels(&[
                    ("worksheet", "worksheets/sheet1.xml"),
                    ("worksheet", "worksheets/sheet2.xml"),
                    ("styles", "styles.xml"),
                    ("sharedStrings", "sharedStrings.xml"),
                    ("calcChain", "calcChain.xml"),
                ]),
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                rels(&[("table", "../tables/table1.xml"), ("comments", "../comments1.xml"), ("vmlDrawing", "../drawings/vmlDrawing1.vml")]),
            ),
            // A1:D4: a table. D: one formula for three cells. F: its rate, G2:G3 an array. Row 6 is empty, and bold.
            (
                "xl/worksheets/sheet1.xml",
                format!(
                    r#"{XML}<worksheet {MAIN} xmlns:x14ac="http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac"><dimension ref="A1:G6"/><sheetViews><sheetView tabSelected="1" workbookViewId="0"/></sheetViews><sheetFormatPr defaultRowHeight="15" x14ac:dyDescent="0.25"/><cols><col min="9" max="9" width="12" style="2" customWidth="1"/></cols><sheetData><row r="1" spans="1:7" x14ac:dyDescent="0.25"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>2</v></c><c r="D1" t="s"><v>3</v></c><c r="F1" s="2"><v>0.2</v></c></row><row r="2" spans="1:7"><c r="A2" t="s"><v>4</v></c><c r="B2"><v>10</v></c><c r="C2" s="1"><v>2.5</v></c><c r="D2" s="1"><f t="shared" ref="D2:D4" si="0">B2*$C2</f><v>25</v></c><c r="F2"><f>Rate*B2</f><v>2</v></c><c r="G2"><f t="array" ref="G2:G3">B2:B3*2</f><v>20</v></c></row><row r="3" spans="1:7"><c r="A3" t="s"><v>5</v></c><c r="B3"><v>20</v></c><c r="C3" s="1"><v>3</v></c><c r="D3" s="1"><f t="shared" si="0"/><v>60</v></c><c r="G3"><v>40</v></c></row><row r="4" spans="1:7"><c r="A4" t="s"><v>5</v></c><c r="B4"><v>30</v></c><c r="C4" s="1"><v>1</v></c><c r="D4" s="1"><f t="shared" si="0"/><v>30</v></c></row><row r="6" s="3" customFormat="1"><c r="B6" s="1"/></row></sheetData><mergeCells count="1"><mergeCell ref="A8:C8"/></mergeCells><conditionalFormatting sqref="B2:B4"><cfRule type="cellIs" priority="1" operator="greaterThan"><formula>15</formula></cfRule></conditionalFormatting><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><legacyDrawing r:id="rId3"/><tableParts count="1"><tablePart r:id="rId1"/></tableParts></worksheet>"#
                ),
            ),
            (
                "xl/worksheets/sheet2.xml",
                format!(
                    r#"{XML}<worksheet {MAIN}><dimension ref="A1:B2"/><sheetData><row r="1"><c r="A1" t="s"><v>3</v></c><c r="B1" s="1"><f>SUM(Data!D2:D4)</f><v>115</v></c></row><row r="2"><c r="A2" t="str"><f>IF(B1&gt;100,"many","few")</f><v>many</v></c><c r="B2"><f>VLOOKUP("x",Data!A:B,2,0)</f><v>7</v></c></row></sheetData></worksheet>"#
                ),
            ),
            (
                "xl/styles.xml",
                format!(
                    r##"{XML}<styleSheet {MAIN}><numFmts count="1"><numFmt numFmtId="164" formatCode="#,##0.00\ &quot;€&quot;"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="4"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="9" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"><alignment horizontal="center"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"##
                ),
            ),
            (
                "xl/sharedStrings.xml",
                format!(
                    r#"{XML}<sst {MAIN} count="9" uniqueCount="6"><si><t>Item</t></si><si><t>Count</t></si><si><t>Price</t></si><si><t>Total</t></si><si><t>Tea</t></si><si><r><rPr><b/></rPr><t xml:space="preserve">Milk </t></r><r><t>fresh</t></r></si></sst>"#
                ),
            ),
            (
                "xl/calcChain.xml",
                format!(
                    r#"{XML}<calcChain {MAIN}><c r="D2" i="1"/><c r="D3"/><c r="D4"/><c r="F2"/><c r="G2" a="1"/><c r="B1" i="2"/><c r="A2"/><c r="B2"/></calcChain>"#
                ),
            ),
            (
                "xl/tables/table1.xml",
                format!(
                    r#"{XML}<table {MAIN} id="1" name="Table1" displayName="Table1" ref="A1:D4" totalsRowShown="0"><autoFilter ref="A1:D4"/><tableColumns count="4"><tableColumn id="1" name="Item"/><tableColumn id="2" name="Count"/><tableColumn id="3" name="Price"/><tableColumn id="4" name="Total"/></tableColumns></table>"#
                ),
            ),
            (
                "xl/comments1.xml",
                format!(
                    r#"{XML}<comments {MAIN}><authors><author>Ann</author></authors><commentList><comment ref="B2" authorId="0"><text><t>To check</t></text></comment></commentList></comments>"#
                ),
            ),
            ("xl/drawings/vmlDrawing1.vml", "<xml/>".into()),
            ("xl/media/image1.png", "not read".into()),
        ];
        pack(&files.map(|(name, text)| (name.to_owned(), text.into_bytes())))
    }

    pub(super) fn open(bytes: &[u8]) -> Edit {
        super::super::super::roomy(|| Ok(Edit::new(read(&Zip::new(bytes.to_vec())?)?, Way::default()))).unwrap()
    }

    pub(super) fn put(edit: &mut Edit, s: usize, cells: &[(&str, &str)]) -> Result<(), String> {
        let done = edit.put(s, cells.iter().map(|(at, text)| (place(at).unwrap(), (*text).to_owned())));
        assert!(!edit.work(None, Instant::now() + Duration::from_secs(60)));
        done
    }

    pub(super) fn cell<'a>(edit: &'a Edit, s: usize, at: &str) -> &'a Cell {
        let (r, c) = place(at).unwrap();
        edit.book.cell((s, r, c)).unwrap()
    }

    pub(super) fn texts(edit: &Edit, s: usize, all: &str) -> String {
        all.split(' ').map(|at| cell(edit, s, at).text.clone()).collect::<Vec<_>>().join("|")
    }

    /// The parts of a file made that are not as in the one before.
    fn changed(before: &[u8], after: &[u8]) -> Vec<&'static str> {
        let (before, after) = (Zip::new(before.to_vec()).unwrap(), Zip::new(after.to_vec()).unwrap());
        let all = [
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/worksheets/_rels/sheet1.xml.rels",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
            "xl/styles.xml",
            "xl/sharedStrings.xml",
            "xl/calcChain.xml",
            "xl/tables/table1.xml",
            "xl/comments1.xml",
            "xl/drawings/vmlDrawing1.vml",
            "xl/media/image1.png",
        ];
        for name in all.iter().filter(|n| n.ends_with("xml")) {
            if let Some(text) = after.text(name) {
                super::super::super::xml(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            }
        }
        all.into_iter().filter(|n| before.get(n) != after.get(n)).collect()
    }

    #[test]
    fn a_number_changed_is_worked_out_everywhere_and_little_is_rewritten() {
        let bytes = like_excel();
        let mut edit = open(&bytes);
        assert_eq!(texts(&edit, 0, "D2 D3 D4 F1"), "25.00 €|60.00 €|30.00 €|20%");
        assert_eq!(cell(&edit, 0, "D4").formula.as_deref(), Some("B4*$C4"));
        put(&mut edit, 0, &[("B3", "2,50")]).unwrap();
        assert_eq!(texts(&edit, 0, "B3 D2 D3 D4"), "2.5|25.00 €|7.50 €|30.00 €");
        assert_eq!(texts(&edit, 1, "B1 A2"), "62.50 €|few");
        // A name, an array and a function Pier does not know: as they were, for Excel to work out.
        let unknown = |s, at| cell(&edit, s, at).state == State::Unknown;
        assert!(unknown(0, "F2") && unknown(0, "G2") && unknown(0, "G3") && unknown(1, "B2") && !unknown(0, "D3"));
        assert_eq!((texts(&edit, 0, "F2 G3"), texts(&edit, 1, "B2")), ("2|40".into(), "7".into()));
        assert!(edit.dirty());
        let new = edit.save(&bytes).unwrap();
        // The list of formulas is still right.
        assert_eq!(changed(&bytes, &new), ["xl/workbook.xml", "xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml"]);
        let zip = Zip::new(new).unwrap();
        let sheet = zip.text("xl/worksheets/sheet1.xml").unwrap();
        let was = Zip::new(bytes).unwrap().text("xl/worksheets/sheet1.xml").unwrap();
        let expected = was
            .replace(r#"<c r="B3"><v>20</v></c>"#, r#"<c r="B3"><v>2.5</v></c>"#)
            .replace("<v>60</v>", "<v>7.5</v>")
            .replace("<f>Rate*B2</f><v>2</v>", "<f>Rate*B2</f>")
            .replace("B2:B3*2</f><v>20</v>", "B2:B3*2</f>");
        assert_eq!(sheet, expected);
        let sheet = zip.text("xl/worksheets/sheet2.xml").unwrap();
        assert!(
            sheet.contains(r#"<c r="A2" t="str"><f>IF(B1&gt;100,"many","few")</f><v>few</v></c>"#) && sheet.contains("0)</f></c>"),
            "{sheet}"
        );
        assert!(zip.text("xl/workbook.xml").unwrap().contains(r#"<calcPr fullCalcOnLoad="1" calcId="191029"/>"#));
        // And taken back: as it was, the values Excel had given too.
        edit.saved();
        assert!(!edit.dirty());
        assert_eq!(edit.undo(), Some((0, ((2, 1), (2, 1)))));
        assert!(edit.dirty() && edit.undo().is_none());
        assert_eq!((texts(&edit, 0, "B3 D3 F2"), texts(&edit, 1, "B1 B2")), ("20|60.00 €|2".into(), "115.00 €|7".into()));
        assert!(cell(&edit, 1, "B2").state == State::Known && cell(&edit, 0, "G3").state == State::Known);
        edit.redo().unwrap();
        assert!(!edit.dirty() && edit.redo().is_none());
        assert_eq!(texts(&edit, 1, "B1 A2"), "62.50 €|few");
    }

    #[test]
    fn cells_filled_and_formulas_changed_make_a_file_that_reads_back() {
        let bytes = like_excel();
        let mut edit = open(&bytes);
        put(&mut edit, 0, &[("D2", "=somme(b2;b3)*1,5"), ("B6", "1 234,5"), ("A6", "Bold"), ("I9", "12"), ("H1", "31/12/2026")]).unwrap();
        put(&mut edit, 0, &[("C5", " <a & \"b\">\u{1}\n"), ("AB12", "'007"), ("A3", ""), ("H2", "=H1+1"), ("H3", "vrai")]).unwrap();
        put(&mut edit, 1, &[("A2", "x")]).unwrap();
        let said = "D2 D3 B6 A6 I9 H1 C5 AB12 A3 H2 H3";
        let shows = "45.00 €|60.00 €|1,234.50 €|Bold|12%|31/12/2026| <a & \"b\">\n|007||01/01/2027|TRUE";
        assert_eq!(texts(&edit, 0, said), shows);
        let new = edit.save(&bytes).unwrap();
        let files = changed(&bytes, &new);
        assert!(files.contains(&"xl/calcChain.xml") && files.contains(&"[Content_Types].xml") && files.contains(&"xl/styles.xml"));
        assert!(
            ["xl/sharedStrings.xml", "xl/tables/table1.xml", "xl/comments1.xml", "xl/media/image1.png"].iter().all(|f| !files.contains(f))
        );
        let zip = Zip::new(new.clone()).unwrap();
        assert!(
            !zip.text("[Content_Types].xml").unwrap().contains("calcChain")
                && !zip.text("xl/_rels/workbook.xml.rels").unwrap().contains("calcChain")
        );
        let sheet = zip.text("xl/worksheets/sheet1.xml").unwrap();
        for part in [
            r#"<c r="D2" s="1"><f>SUM(B2,B3)*1.5</f><v>45</v></c>"#,
            r#"<c r="D3" s="1"><f>B3*$C3</f><v>60</v></c>"#,
            r#"<c r="D4" s="1"><f>B4*$C4</f><v>30</v></c>"#,
            r#"<dimension ref="A1:AB12"/>"#,
            r#"<c r="A3"/>"#,
            r#"<row r="5"><c r="C5" t="inlineStr">"#,
            r#"<row r="6" s="3" customFormat="1"><c r="A6" s="3" t="inlineStr"><is><t xml:space="preserve">Bold</t></is></c><c r="B6" s="1">"#,
            r#"</row><row r="9"><c r="I9" s="2"><v>0.12</v></c></row><row r="12"><c r="AB12" t="inlineStr"><is>"#,
        ] {
            assert!(sheet.contains(part), "{part} in {sheet}");
        }
        assert!(zip.text("xl/styles.xml").unwrap().contains(r#"<cellXfs count="5">"#));
        // Read again, then as it was before the first change: only what is typed goes in.
        let again = open(&new);
        assert_eq!(texts(&again, 0, said), shows);
        assert_eq!(texts(&again, 1, "A2"), "x");
        assert_eq!(cell(&again, 0, "D4").formula.as_deref(), Some("B4*$C4"));
        assert_eq!(again.book.look(0, (0, 0)), 0);
        while edit.undo().is_some() {}
        assert_eq!(texts(&edit, 0, "D2 D3 A3"), "25.00 €|60.00 €|Milk fresh");
    }

    #[test]
    fn what_excel_would_not_accept_is_refused() {
        let bytes = like_excel();
        let mut edit = open(&bytes);
        for (at, text, why) in [
            ("A1", "Name", "headings"),
            ("G3", "1", "array formula"),
            ("B2", "=SUM(B3", "not complete"),
            ("B2", "=B3 B4", "not complete"),
            ("B2", "=IF(1)", "not complete"),
            ("B2", "=3 € + 2", "not complete"),
            ("B2", "=SORT(B3:B4)", "several cells"),
            ("B2", &"x".repeat(CELL + 1), "32,767"),
        ] {
            // None of the cells changes, those before it neither.
            let said = put(&mut edit, 0, &[("B4", "5"), (at, text)]).unwrap_err();
            assert!(said.contains(why), "{at} {text}: {said}");
        }
        assert!(!edit.dirty() && edit.save(&bytes).is_ok());
        assert!(put(&mut edit, 0, &[("B8", "lost")]).unwrap_err().contains("merged"));
        assert!(put(&mut edit, 0, &[("B2", "='Some up'!A1")]).unwrap_err().contains("no sheet named Some up"));
        put(&mut edit, 0, &[("B8", "")]).unwrap();
        assert!(!edit.dirty() && edit.whole(0, (7, 1)) == ((7, 0), (7, 2)));
        // A protected sheet, with one cell to fill in.
        let zip = Zip::new(bytes.clone()).unwrap();
        let sheet = zip.text("xl/worksheets/sheet2.xml").unwrap().replace("</sheetData>", r#"</sheetData><sheetProtection sheet="1"/>"#);
        let styles =
            zip.text("xl/styles.xml").unwrap().replace(r#"xfId="0" applyNumberFormat="1"/>"#, r#"xfId="0"><protection locked="0"/></xf>"#);
        let mut edit = open(&zip.with(&[("xl/worksheets/sheet2.xml", Some(sheet.into())), ("xl/styles.xml", Some(styles.into()))]));
        assert!(put(&mut edit, 1, &[("A1", "x")]).unwrap_err().contains("protected"));
        put(&mut edit, 1, &[("B1", "5")]).unwrap();
    }

    #[test]
    fn a_file_with_other_names_for_its_parts_is_written_the_same_way() {
        let zip = Zip::new(like_excel()).unwrap();
        // Another program's: names with a prefix, rows and cells without their places, nothing in the second sheet.
        let first = r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row><x:c><x:v>1</x:v></x:c><x:c/><x:c><x:f>A1+1</x:f></x:c></x:row><x:row/><x:row><x:c><x:v>3</x:v></x:c></x:row></x:sheetData></x:worksheet>"#;
        let second = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#;
        let bytes = zip.with(&[
            ("xl/worksheets/sheet1.xml", Some(first.into())),
            ("xl/worksheets/sheet2.xml", Some(second.into())),
            ("xl/worksheets/_rels/sheet1.xml.rels", None),
        ]);
        let mut edit = open(&bytes);
        assert_eq!(texts(&edit, 0, "A1 C1 A3"), "1|2|3");
        put(&mut edit, 0, &[("A1", "4"), ("B2", "x"), ("B4", "=SUM(A:A)")]).unwrap();
        put(&mut edit, 1, &[("B2", "5"), ("A2", "6")]).unwrap();
        let new = Zip::new(edit.save(&bytes).unwrap()).unwrap();
        let sheet = new.text("xl/worksheets/sheet1.xml").unwrap();
        let is_there = r#"<x:row><x:c r="A1"><x:v>4</x:v></x:c><x:c/><x:c><x:f>A1+1</x:f><x:v>5</x:v></x:c></x:row><x:row><x:c r="B2" t="inlineStr"><x:is><x:t xml:space="preserve">x</x:t></x:is></x:c></x:row><x:row><x:c><x:v>3</x:v></x:c></x:row><x:row r="4"><x:c r="B4"><x:f>SUM(A:A)</x:f><x:v>7</x:v></x:c></x:row></x:sheetData>"#;
        assert!(sheet.contains(is_there), "{sheet}");
        let sheet = new.text("xl/worksheets/sheet2.xml").unwrap();
        assert!(sheet.contains(r#"<sheetData><row r="2"><c r="A2"><v>6</v></c><c r="B2"><v>5</v></c></row></sheetData>"#), "{sheet}");
    }

    #[test]
    fn what_is_typed_is_read_as_it_is_meant() {
        for (text, number, shows) in [
            ("12", 12.0, "12"),
            ("2,50", 2.5, "2.5"),
            ("-2.5", -2.5, "-2.5"),
            (",5", 0.5, "0.5"),
            ("+5", 5.0, "5"),
            ("12,5 %", 0.125, "12.5%"),
            ("2,50 €", 2.5, "2.50 €"),
            ("-€3", -3.0, "-3 €"),
            ("$1,234.50", 1234.5, "$1,234.50"),
            ("1.500 €", 1.5, "1.500 €"),
            ("1 500 €", 1500.0, "1,500 €"),
            ("1 234,5", 1234.5, "1,234.5"),
            ("1\u{202F}234\u{A0}567", 1_234_567.0, "1,234,567"),
            ("1.234,50", 1234.5, "1,234.50"),
            ("1,234", 1234.0, "1,234"),
            ("0,125", 0.125, "0.125"),
            ("1e+3", 1000.0, "1000"),
            ("31/12/2026", 46387.0, "31/12/2026"),
            ("3/4/26", 46115.0, "03/04/2026"),
            ("12/31/2026", 46387.0, "12/31/2026"),
            ("2026-12-31", 46387.0, "2026-12-31"),
            ("31.12.2026", 46387.0, "31/12/2026"),
            ("14:30", 14.5 / 24.0, "14:30"),
            ("14h30", 14.5 / 24.0, "14:30"),
            ("36:00", 1.5, "36:00:00"),
            ("31/12/2026 12:00", 46387.5, "31/12/2026 12:00"),
        ] {
            let (value, format) = entered(text, "General", Way::default());
            assert_eq!(value, Value::Number(number), "{text}");
            assert_eq!(shown(&value, if format.is_empty() { "General" } else { &format }, false), shows, "{text}");
        }
        // On a computer that writes a comma before the decimals.
        assert_eq!(entered("1,234", "General", Way { comma: true, ..Way::default() }), (Value::Number(1.234), String::new()));
        assert_eq!(entered("12", "0.00%", Way::default()).0, Value::Number(0.12));
        assert_eq!(entered("Faux", "General", Way::default()).0, Value::Yes(false));
        for text in [
            "007",
            "06 12 34 56 78",
            "1.2.3",
            "192.168.1.10",
            "31/02/2026",
            "12E5",
            "1234567890123456",
            "10-20",
            "Tea 5",
            "-",
            "€",
            " a ",
            "12:75",
            "1 23",
            "%",
        ] {
            assert_eq!(entered(text, "General", Way::default()).0, Value::Text(text.into()), "{text}");
        }
        assert_eq!(entered("'12", "General", Way::default()).0, Value::Text("12".into()));
        assert_eq!(entered("12", "@", Way::default()).0, Value::Text("12".into()));
    }

    #[test]
    fn what_a_cell_holds_can_be_typed_again() {
        let bytes = like_excel();
        let mut edit = open(&bytes);
        for text in [
            "31/12/2026",
            "31/12/2026 14:30:00",
            "2.5",
            "'12",
            "'=a",
            "TRUE",
            "=B2*2",
            "7%",
            "0.30000000000000004",
            "1E+20",
            "1.5E-9",
            "Tea",
            "14:30:00",
        ] {
            // Each on a cell without a look of its own.
            put(&mut edit, 0, &[("K20", text)]).unwrap();
            assert_eq!(edit.said(0, (19, 10)), text);
            let value = cell(&edit, 0, "K20").value.clone();
            let said = edit.said(0, (19, 10));
            put(&mut edit, 0, &[("K21", &said)]).unwrap();
            assert_eq!(cell(&edit, 0, "K21").value, value, "{text}");
            while edit.undo().is_some() {}
        }
    }

    #[test]
    fn formulas_are_read_in_french_and_in_english() {
        for (typed, read) in [
            ("sum(a1,b2)", "SUM(A1,B2)"),
            ("SI(A1>1,5;\"a;b\";'It''s'!b2)", "IF(A1>1.5,\"a;b\",'It''s'!B2)"),
            ("A1*1,2", "A1*1.2"),
            ("ROUND(A1,2)", "ROUND(A1,2)"),
            ("NB.SI(A:A;\">0\")", "COUNTIF(A:A,\">0\")"),
            ("IF(A1,,1)", "IF(A1,,1)"),
            ("-A1%+(2^3)", "-A1%+(2^3)"),
            ("SUM({1;2})", "SUM({1;2})"),
            ("TODAY()", "TODAY()"),
            ("LOG10(5)", "LOG10(5)"),
            ("\"a\"\"b\"&A1", "\"a\"\"b\"&A1"),
        ] {
            assert_eq!(formula(typed).as_deref(), Ok(read), "{typed}");
        }
        for wrong in [
            "A1+",
            "SUM(A1",
            "SUM()",
            "1 2",
            "A1(2)",
            "(1,2)",
            "*2",
            "SUM(A1;;)+",
            "'a'",
            "\"a",
            "50 €",
            "LET(x,1,x)",
            "A1:",
            "!A1",
            "3{",
            "ROUND(1)",
            "Table1[Price]",
            "A1#",
            "{A1,2}",
            "{1,2",
            "$A+1",
        ] {
            assert!(formula(wrong).is_err(), "{wrong}");
        }
        for (from, to) in [
            ("A1+$A1+A$1+$A$1", "B3+$A3+B$1+$A$1"),
            ("SUM(A:B,2:3)", "SUM(B:C,4:5)"),
            ("'A1'!A1&\"A1\"&LOG10(A1)", "'A1'!B3&\"A1\"&LOG10(B3)"),
            ("Table1[A1]+Rate1", "Table1[A1]+Rate1"),
        ] {
            assert_eq!(moved(from, 2, 1), to);
        }
    }

    #[test]
    fn a_formula_excel_could_not_read_is_refused() {
        for (typed, read) in [
            ("SUM(2:3)", "SUM(2:3)"),
            ("SUM(Data!$2:3)", "SUM(Data!$2:3)"),
            ("SOMME(A1:DECALER(A1;1;1))", "SUM(A1:OFFSET(A1,1,1))"),
            ("SOUS.TOTAL(9;A1:A5)", "SUBTOTAL(9,A1:A5)"),
            ("Max.si.ens(A:A;B:B;1)", "MAXIFS(A:A,B:B,1)"),
            ("SI(ESTNA(A1);TEMPS(1;2;3);VRAI())", "IF(ISNA(A1),TIME(1,2,3),TRUE())"),
            ("SUM({1,TRUE;\"a,b\",2})", "SUM({1,TRUE;\"a,b\",2})"),
            // What Pier does not mark itself keeps its mark.
            ("_xlfn.ENCODEURL(_xlfn.CONCAT(A1))", "_xlfn.ENCODEURL(CONCAT(A1))"),
        ] {
            assert_eq!(formula(typed).as_deref(), Ok(read), "{typed}");
        }
        for wrong in [
            "=",
            "SUM(B2:10)",
            "SUM(2:B2)",
            "Data!5",
            "SUM(A1:\"x\")",
            "DATE(2026;1)",
            "STXT(A1;3)",
            "TEXTE(A1)",
            "MOD(5)",
            "INDEX(A1:A3)",
            "PI(1)",
            "SUMIFS(A:A;B:B)",
            "COUNTIFS(A:A;1;B:B)",
        ] {
            assert_eq!(formula(wrong), Err(WRONG), "{wrong}");
        }
        assert!(FUNCTIONS.split(['|', '\n']).filter(|f| !f.is_empty()).all(|f| {
            let f: Vec<&str> = f.split(' ').collect();
            let count = |i: usize| f[f.len() - i].parse::<usize>().unwrap();
            (3..=4).contains(&f.len()) && count(2) <= count(1)
        }));
        // An unknown one, unless the book has it already; `=` alone.
        let mut edit = open(&like_excel());
        assert!(put(&mut edit, 0, &[("K1", "=SOMM(B2)")]).unwrap_err().contains("no function SOMM"));
        assert!(put(&mut edit, 0, &[("K1", "=")]).unwrap_err().contains("not complete"));
        edit.book.sheets[1].rows[1][1].formula = Some("MyMacro(Data!B2)".into());
        put(&mut edit, 0, &[("K1", "=mymacro(B3)")]).unwrap();
        assert_eq!(edit.said(0, (0, 10)), "=MYMACRO(B3)");
        // Pi's books too.
        let mut left = vec![];
        super::super::super::roomy(|| make(&Look::default(), "a\n=DATE(2026)\n=SUM(A1:2)\n", true, "x", &mut left)).unwrap();
        assert_eq!(left.iter().filter(|l| l.contains("not a formula")).count(), 2, "{left:?}");
    }

    #[test]
    fn a_comma_is_a_decimal_one_in_a_french_formula_only() {
        for (typed, read) in [
            ("SOMME(B2*1,2)", "SUM(B2*1.2)"),
            ("MOYENNE(2,5)", "AVERAGE(2.5)"),
            ("SI(B2>0;MAX(B2,10);0)", "IF(B2>0,MAX(B2,10),0)"),
            ("SI(B2>0;ROUND(B2*1,2);1,5)", "IF(B2>0,ROUND(B2*1,2),1.5)"),
            ("SOMME(ROUND(B2,1)*1,5)", "SUM(ROUND(B2,1)*1.5)"),
            ("SUM(A1*2,3)", "SUM(A1*2,3)"),
            ("SUM(A1*2,3;5)", "SUM(A1*2.3,5)"),
            ("ARRONDI(A1,2)", "ROUND(A1,2)"),
            // All between two values: one stands beside a cell, or a number would have two.
            ("RECHERCHEV(A1,B1:C9,2,0)", "VLOOKUP(A1,B1:C9,2,0)"),
            ("SI(B2>0,1,0)", "IF(B2>0,1,0)"),
        ] {
            assert_eq!(formula(typed).as_deref(), Ok(read), "{typed}");
        }
    }

    #[test]
    fn a_cell_of_words_keeps_them_and_a_copy_keeps_its_value() {
        let bytes = like_excel();
        let zip = Zip::new(bytes.clone()).unwrap();
        // The look of column I: Excel's own number for Text.
        let words = zip.text("xl/styles.xml").unwrap().replace(r#"<xf numFmtId="9""#, r#"<xf numFmtId="49""#);
        let mut edit = open(&zip.with(&[("xl/styles.xml", Some(words.into()))]));
        for (at, text) in [("I2", "+33612345678"), ("I3", "3/4/2026"), ("I4", "=A2"), ("I5", "'12"), ("I7", "0.5")] {
            put(&mut edit, 0, &[(at, text)]).unwrap();
            assert_eq!(cell(&edit, 0, at).value, Value::Text(text.trim_start_matches('\'').into()));
            assert_eq!(cell(&edit, 0, at).look, 2);
        }
        put(&mut edit, 0, &[("I5", "''12")]).unwrap();
        assert_eq!((edit.said(0, (4, 8)), &cell(&edit, 0, "I5").value), ("''12".into(), &Value::Text("'12".into())));
        // The words in an ordinary cell, a number in one for words.
        let copy = |edit: &mut Edit, from: &str, to: &str| {
            let held = edit.held(0, place(from).unwrap());
            edit.put(0, [(place(to).unwrap(), held)]).unwrap();
            cell(edit, 0, to).clone()
        };
        assert_eq!(copy(&mut edit, "I2", "K2").value, Value::Text("+33612345678".into()));
        assert_eq!(copy(&mut edit, "B2", "I9").value, Value::Number(10.0));
        // In a cell that shows a part of a hundred; an error; a number that takes the place of the same in words.
        let mut edit = open(&bytes);
        put(&mut edit, 0, &[("K1", "3"), ("K2", "=1/0"), ("K3", "'3"), ("K4", "2,50 €")]).unwrap();
        let shown = copy(&mut edit, "K1", "I1");
        assert_eq!((shown.value, shown.text.as_str()), (Value::Number(3.0), "300%"));
        edit.book.sheets[0].rows[1][10].formula = None;
        assert_eq!(copy(&mut edit, "K2", "K5").value, Value::Error("#DIV/0!".into()));
        assert_eq!(copy(&mut edit, "K1", "K3").value, Value::Number(3.0));
        assert_eq!(copy(&mut edit, "K4", "K6").text, "2.50 €");
    }

    #[test]
    fn what_is_copied_is_read_back_the_same_on_this_computer() {
        let bytes = like_excel();
        let cells = [("K1", "1 234"), ("K2", "1 234,50"), ("K3", "7,5 %"), ("K4", "2026-04-03"), ("K5", "'1,234")];
        for way in [Way::default(), Way { comma: true, month_first: false }, Way { comma: false, month_first: true }] {
            let mut edit = open(&bytes);
            edit.way = way;
            put(&mut edit, 0, &cells).unwrap();
            // Shown with the day first, on any computer.
            edit.book.looks.push(CellLook { format: "dd/mm/yyyy".into(), ..Default::default() });
            let look = edit.book.looks.len() as u32 - 1;
            let day = &mut edit.book.sheets[0].rows[3][10];
            (day.look, day.text) = (look, "03/04/2026".into());
            for r in 0..4 {
                let text = edit.clip(0, (r, 10));
                assert_eq!(entered(&text, "General", way).0, edit.book.sheets[0].rows[r][10].value, "{text}");
            }
            assert_eq!(edit.clip(0, (4, 10)), "1,234");
        }
    }

    #[test]
    fn days_hours_amounts_and_lines_are_read_as_excel_reads_them() {
        let american = Way { comma: false, month_first: true };
        for (text, way, number, shows) in [
            ("3/4/2026", american, 46085.0, "03/04/2026"),
            ("31/12/2026", american, 46387.0, "31/12/2026"),
            ("2:30 PM", american, 14.5 / 24.0, "2:30 PM"),
            ("12 am", american, 0.0, "12:00 AM"),
            ("3/4/2026 2:30 pm", american, 46085.0 + 14.5 / 24.0, "03/04/2026 2:30 PM"),
            ("(50)", american, -50.0, "-50"),
            ("($1,234.50)", american, -1234.5, "-$1,234.50"),
        ] {
            let (value, format) = entered(text, "General", way);
            assert_eq!(value, Value::Number(number), "{text}");
            assert_eq!(shown(&value, if format.is_empty() { "General" } else { &format }, false), shows, "{text}");
        }
        // This year.
        for (text, way) in [("31/12", Way::default()), ("12/31", american)] {
            let (value, format) = entered(text, "General", way);
            assert_eq!(shown(&value, &format, false), text);
        }
        for text in ["100\n200", "1\n234\n567", "100\t200", "31/12/\n2026", "13 PM", "(-5)", "12/31", "PM"] {
            assert_eq!(entered(text, "General", Way::default()).0, Value::Text(text.into()), "{text}");
        }
        let mut edit = open(&like_excel());
        edit.way = american;
        put(&mut edit, 0, &[("K1", "3/4/2026"), ("K2", "+B2*2"), ("K3", "-B2"), ("K4", "- Tea"), ("K5", "'-B2"), ("K6", "-B2+")]).unwrap();
        assert_eq!(texts(&edit, 0, "K1 K2 K3 K4 K5 K6"), "03/04/2026|20|-10|- Tea|-B2|-B2+");
        let said: Vec<String> = (0..5).map(|r| edit.said(0, (r, 10))).collect();
        assert_eq!(said, ["03/04/2026", "=+B2*2", "=-B2", "- Tea", "'-B2"]);
    }

    #[test]
    fn formulas_follow_a_cell_moved() {
        let area = |a: &str, b: &str| (place(a).unwrap(), place(b).unwrap());
        // B2:B3 of Data goes two rows down and one column right in the sheet Sum up.
        for (formula, own, home, now) in [
            ("$B$2*B3+B4", "Data", "Data", "'Sum up'!$C$4*'Sum up'!C5+B4"),
            ("SUM(B2:B3,B2:B4)", "Data", "Data", "SUM('Sum up'!C4:C5,B2:B4)"),
            ("Data!B2&\"B2\"&B2", "Sum up", "Sum up", "'Sum up'!C4&\"B2\"&B2"),
            ("B2+A1+Data!A1+LOG10(B3)", "Data", "Sum up", "C4+Data!A1+Data!A1+LOG10(C5)"),
            ("[1]Data!B2+Jan:Data!B2+'It''s'!B2+B2x+T[B2]", "Data", "Data", "[1]Data!B2+Jan:Data!B2+'It''s'!B2+B2x+T[B2]"),
        ] {
            assert_eq!(followed(formula, own, home, ("Data", area("B2", "B3")), ("Sum up", 2, 1)), now);
        }
        let bytes = like_excel();
        let mut edit = open(&bytes);
        let held = vec![(place("H9").unwrap(), edit.held(0, place("B2").unwrap()))];
        edit.clear(0, place("B2").unwrap(), place("B2").unwrap()).unwrap();
        edit.carry((0, area("B2", "B2")), (1, place("H9").unwrap()), held).unwrap();
        assert!(!edit.work(None, Instant::now() + Duration::from_secs(60)));
        assert_eq!((cell(&edit, 0, "D2").formula.as_deref(), texts(&edit, 0, "D2")), (Some("'Sum up'!H9*$C2"), "25.00 €".into()));
        assert_eq!(texts(&edit, 1, "B1 H9"), "115.00 €|10");
        let again = open(&edit.save(&bytes).unwrap());
        assert_eq!(texts(&again, 0, "D2 D3"), "25.00 €|60.00 €");
        // All in one step, whose place is where the cell went.
        assert_eq!(edit.undo(), Some((1, area("H9", "H9"))));
        assert_eq!(cell(&edit, 0, "D2").formula.as_deref(), Some("B2*$C2"));
    }

    #[test]
    fn hidden_rows_are_not_emptied() {
        let zip = Zip::new(like_excel()).unwrap();
        let name = "xl/worksheets/sheet1.xml";
        let text = zip.text(name).unwrap();
        let hidden = text.replacen(r#"r="3""#, r#"r="3" hidden="1""#, 1);
        assert_ne!(text, hidden);
        let mut edit = open(&zip.with(&[(name, Some(hidden.into()))]));
        edit.clear(0, (1, 1), (3, 1)).unwrap();
        assert_eq!(texts(&edit, 0, "B2 B3 B4"), "|20|");
    }

    #[test]
    fn a_long_book_is_changed_in_a_moment() {
        // 20,000 rows: each with a formula of its row, one of all by a rate, a running total; a sum of them.
        let rows: String = (2..20_002).map(|r| format!("{r},=A{r}*2,=A{r}*$F$1,=N(D{})+A{r},=SUM(A{r}:A{})\n", r - 1, r + 3)).collect();
        let text = format!("a,b,c,d,e,3\n{},=SUM(B2:B20001)\n", rows.trim_end()).replace("N(D1)", "0").replace("N(", "(");
        let bytes = super::super::super::roomy(|| make(&Look::default(), &text, true, "x", &mut vec![])).unwrap();
        let mut edit = open(&bytes);
        let sight = || Some((0, 0..60, 0..8));
        let mut timed = |at: &str, text: &str| {
            let start = Instant::now();
            edit.put(0, [(place(at).unwrap(), text.to_owned())]).unwrap();
            let put = start.elapsed();
            let mut frames = vec![];
            loop {
                let start = Instant::now();
                let more = edit.work(sight(), start + Duration::from_millis(2));
                frames.push(start.elapsed());
                if !more {
                    break;
                }
            }
            eprintln!("{at}: written in {put:?}, then {} frames of {:?} at most", frames.len(), frames.iter().max().unwrap());
        };
        timed("A19990", "5");
        timed("F1", "4");
        timed("A2", "7");
        let start = Instant::now();
        let new = edit.save(&bytes).unwrap();
        eprintln!("saved in {:?}", start.elapsed());
        let again = open(&new);
        let sum: f64 = (2..20_002)
            .map(|r| match r {
                2 => 7.0,
                19990 => 5.0,
                r => f64::from(r),
            })
            .sum();
        assert_eq!(cell(&again, 0, "D20001").value, Value::Number(sum));
        assert_eq!(cell(&again, 0, "F20001").value, Value::Number(sum * 2.0));
        assert_eq!(texts(&again, 0, "C2 C3 E19990"), "28|12|59981");
    }
}
