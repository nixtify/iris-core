//! The line of a note's text that a list shows under its title.

use super::inline::plain;
use crate::text::{cut_before, fold_name, is_blank};

/// How many characters of a text are looked at.
pub(super) const READ: usize = 2000;

/// A preview is at most this long.
const LENGTH: usize = 160;

/// The first line of a note with something to see, without the signs of Markdown. Rules, the fences around code and a
/// heading that only repeats `title` are passed over. `start` is the text, or its first [`READ`] characters.
pub(super) fn preview(title: &str, start: &str) -> String {
    let mut start = start.replace("\r\n", "\n");
    // an address that is longer than what was read, such as a picture written into the text, ends here
    if start.rfind("](").is_some_and(|at| !start[at..].contains([')', '\n'])) {
        start.push(')');
    }
    let mut lines = start.split(['\n', '\r', '\u{2028}', '\u{2029}']).map(str::trim).peekable();
    let mut fence: Option<Fence> = None;
    while let Some(line) = lines.next() {
        if line.is_empty() {
            continue;
        }
        let text = match &fence {
            Some(open) => {
                let code = if open.quoted { line.trim_start_matches(['>', ' ']) } else { line };
                if open.ends_with(code) {
                    fence = None;
                    continue;
                }
                code.to_string()
            }
            None => {
                let next = lines.clone().find(|line| !line.is_empty()).unwrap_or_default();
                let (rest, heading) = without_markers(line, next);
                fence = Fence::begin(rest, line.starts_with('>'));
                if fence.is_some() || is_rule(rest) {
                    continue;
                }
                let text = plain(rest);
                let heading = heading || lines.peek().is_some_and(|next| next.starts_with(['=', '-']) && is_rule(next));
                if heading && fold_name(&text) == fold_name(title) {
                    continue;
                }
                text
            }
        };
        if !text.chars().all(|c| is_blank(c) || c.is_control()) {
            return shortened(&text);
        }
    }
    String::new()
}

/// `text` with single spaces, up to [`LENGTH`].
fn shortened(text: &str) -> String {
    let mut line = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = line.char_indices().nth(LENGTH) {
        line.truncate(cut_before(&line, end));
    }
    line.truncate(line.trim_end().len());
    line
}

/// The line that begins a block of code.
struct Fence {
    sign: char,
    length: usize,
    quoted: bool,
}

impl Fence {
    fn begin(line: &str, quoted: bool) -> Option<Self> {
        let sign = line.chars().next().filter(|c| ['`', '~'].contains(c))?;
        let rest = line.trim_start_matches(sign);
        let length = line.len() - rest.len();
        // three backticks and a word and three more are code within a line
        (length >= 3 && !(sign == '`' && rest.contains('`'))).then_some(Self { sign, length, quoted })
    }

    fn ends_with(&self, line: &str) -> bool {
        line.len() >= self.length && line.chars().all(|c| c == self.sign)
    }
}

/// A line across the page, or the one that makes a heading of the line above it.
fn is_rule(line: &str) -> bool {
    let mut signs = line.chars().filter(|c| !c.is_whitespace());
    let Some(first) = signs.next().filter(|c| "-*_=".contains(*c)) else { return false };
    signs.clone().count() >= 2 && signs.all(|c| c == first)
}

/// `line` without what says that it is a quote, an item of a list, a task or a heading, and whether it is a heading.
/// `next` is the next line with something in it.
fn without_markers<'a>(line: &'a str, next: &str) -> (&'a str, bool) {
    let mut line = line;
    loop {
        line = line.trim_start();
        if let Some(quoted) = line.strip_prefix('>') {
            line = quoted;
        } else if let Some(item) = after_marker(line, &["-", "*", "+"]).or_else(|| after_number(line, next)) {
            line = after_marker(item, &BOXES).unwrap_or(item);
        } else if let Some(heading) = after_marker(line, &["#", "##", "###", "####", "#####", "######"]) {
            let open = heading.trim_end_matches('#');
            return (if open.is_empty() || open.ends_with(char::is_whitespace) { open } else { heading }, true);
        } else {
            return (line, false);
        }
    }
}

const BOXES: [&str; 3] = ["[ ]", "[x]", "[X]"];

/// What follows one of `markers`, which count only with white space behind them.
fn after_marker<'a>(line: &'a str, markers: &[&str]) -> Option<&'a str> {
    let rest = markers.iter().filter_map(|marker| line.strip_prefix(marker)).find(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))?;
    Some(rest.trim_start())
}

/// What follows the number of the first item of a list. "1. Mai" looks the same and must keep its number, so the line
/// also has to be empty behind it or have a box, or the next one goes on counting.
fn after_number<'a>(line: &'a str, next: &str) -> Option<&'a str> {
    let (number, sign, item) = numbered(line)?;
    // Markdown counts by itself, so every item may have the same number
    let goes_on = || numbered(next.trim_start_matches(['>', ' '])).is_some_and(|(n, s, _)| s == sign && [number, number + 1].contains(&n));
    let begins = number <= 1 && (after_marker(item, &BOXES).is_some() || goes_on());
    (begins || item.is_empty()).then_some(item)
}

/// The number at the beginning of `line`, the sign behind it and the rest: 1, '.' and "Milch" for "1. Milch".
fn numbered(line: &str) -> Option<(u32, char, &str)> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let number = line[..digits].parse().ok()?;
    let sign = line[digits..].chars().next().filter(|c| ['.', ')'].contains(c))?;
    Some((number, sign, after_marker(&line[digits..], &[".", ")"])?))
}
