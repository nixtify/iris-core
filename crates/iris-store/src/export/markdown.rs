//! Plain text and Markdown inside a Markdown file.

use crate::text::breaks_line;

/// One line of plain text so that Markdown shows it as it is: "2 * 3" stays, "*" around a word gets a backslash.
/// Characters that mean nothing where they stand are left alone, because the file is read as text too.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::new();
    for (at, c) in text.char_indices() {
        if breaks_line(c) {
            out.push(' ');
            continue;
        }
        let (before, after) = (&text[..at], &text[at + c.len_utf8()..]);
        if has_meaning(c, before, after) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn has_meaning(c: char, before: &str, after: &str) -> bool {
    let (left, right) = (before.chars().next_back(), after.chars().next());
    let is_space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let is_letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let alone = is_space(left) && is_space(right);
    let word = before.rsplit(char::is_whitespace).next().unwrap_or_default();
    // a backslash would become part of the address, so characters that are common in one go without
    let in_address = ["https://", "http://", "www."].iter().any(|start| word.contains(start));
    match c {
        '\\' | '`' | '[' => true,
        '*' => !alone,
        '~' => !alone && !in_address,
        '_' => !alone && !in_address && !(is_letter(left) && is_letter(right)),
        '#' => is_space(left),
        '<' => right.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')),
        '&' => !in_address && after.split_once(';').is_some_and(|(name, _)| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '#')),
        _ => false,
    }
}

/// Markdown as a quote, each line behind `indent` and otherwise as it is; nothing for a text without anything to see.
pub(super) fn quote(markdown: &str, indent: &str) -> String {
    if markdown.trim().is_empty() {
        return String::new();
    }
    let text = markdown.replace("\r\n", "\n").replace('\r', "\n");
    text.lines().map(|line| if line.is_empty() { format!("{indent}>\n") } else { format!("{indent}> {line}\n") }).collect()
}
