//! Text made short or readable for display.

/// At most `max` characters, with `…` when cut.
pub fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// "1 file", "3 files": for a word whose plural only takes an s.
pub fn count(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// A file's size, "12 KB" or "3.4 MB", in 1024s as Windows counts.
pub fn size(bytes: u64) -> String {
    let kb = bytes.div_ceil(1024);
    if kb >= 1024 { format!("{:.1} MB", kb as f64 / 1024.0) } else { format!("{kb} KB") }
}

/// The last part of a path, or the whole path for a drive root.
pub fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// At most `max` bytes (cut on a character boundary), with ` …` when cut. Takes the string so short text is not copied.
pub fn cap_bytes(mut text: String, max: usize) -> String {
    if text.len() > max {
        text.truncate(text.floor_char_boundary(max));
        text.push_str(" …");
    }
    text
}

/// The end of `text`: its last `lines` lines, at most `max` bytes of them, under a `…` line when cut.
pub fn tail(text: &str, lines: usize, max: usize) -> String {
    let near = &text[text.ceil_char_boundary(text.len().saturating_sub(max))..];
    let start = near.rmatch_indices('\n').nth(lines - 1).map_or(0, |(at, _)| at + 1);
    let end = &near[start..];
    if end.len() < text.len() { format!("…\n{end}") } else { end.to_owned() }
}

/// What a provider's error says, out of its JSON: `401: {"message": "API key expired.", ...}` gives
/// ("API key expired.", Some("401")); other text stays whole.
pub fn error_parts(text: &str) -> (String, Option<String>) {
    let Some(start) = text.find('{') else { return (text.trim().to_owned(), None) };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text[start..]) else { return (text.trim().to_owned(), None) };
    let message = json["message"].as_str().or_else(|| json["error"]["message"].as_str()).or_else(|| json["error"].as_str());
    let code = text[..start].trim().trim_end_matches(':').trim();
    let code = code.chars().all(|c| c.is_ascii_digit()).then(|| code.to_owned()).filter(|c| !c.is_empty());
    match message {
        Some(m) => (m.trim().to_owned(), code),
        None => (text.trim().to_owned(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_on_characters_and_says_so() {
        assert_eq!(shorten("abcdef", 3), "abc…");
        assert_eq!(shorten("abc", 3), "abc");
        assert_eq!(shorten("éèà", 2), "éè…");
        assert_eq!(cap_bytes("éé".into(), 3), "é …", "never splits a character");
        assert_eq!(cap_bytes("ok".into(), 3), "ok");
        assert_eq!(tail("a\nb\nc", 2, 100), "…\nb\nc");
        assert_eq!(tail("a\nb\nc", 3, 100), "a\nb\nc");
        assert_eq!(tail("éé", 5, 3), "…\né", "never splits a character");
    }

    #[test]
    fn numbers_said_in_words() {
        assert_eq!([0, 1, 2].map(|n| count(n, "file")), ["0 files", "1 file", "2 files"]);
        assert_eq!([1, 1024 * 1023, 1024 * 1024, 5_000_000].map(size), ["1 KB", "1023 KB", "1.0 MB", "4.8 MB"]);
    }

    #[test]
    fn a_provider_error_says_its_message() {
        let raw = r#"401: {"message":"API key expired.","code":401,"metadata":{"headers":{}}}"#;
        assert_eq!(super::error_parts(raw), ("API key expired.".into(), Some("401".into())));
        let nested = r#"{"error":{"message":"Rate limited"}}"#;
        assert_eq!(super::error_parts(nested), ("Rate limited".into(), None));
        assert_eq!(super::error_parts("Pi has quit."), ("Pi has quit.".into(), None));
    }
}
