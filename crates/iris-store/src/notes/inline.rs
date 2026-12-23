//! A line of Markdown as the text one reads. It follows the rules of CommonMark for what is a sign and what is a letter,
//! so that "2 * 3" and `file_name` stay; two rare ones are left out (signs whose number is a multiple of three, and
//! links whose address stands elsewhere in the text).

enum Part {
    Text(String),
    /// Signs next to each other that make text bold, italic or crossed out, when they find others that fit.
    Signs { sign: char, count: usize, opens: bool, closes: bool },
}

/// `line` without the signs around bold, italic and crossed out text and around code, and links as their text.
pub(super) fn plain(line: &str) -> String {
    let mut parts = split(&line.chars().collect::<Vec<_>>());
    pair(&mut parts);
    let written = parts.into_iter().map(|part| match part {
        Part::Text(text) => text,
        Part::Signs { sign, count, .. } => sign.to_string().repeat(count),
    });
    written.collect()
}

/// Takes the signs apart from the text and resolves everything else: links, code and characters written with `\`.
fn split(line: &[char]) -> Vec<Part> {
    let mut parts = Vec::new();
    // the places in `parts` where a link may have begun
    let mut brackets = Vec::new();
    let mut at = 0;
    while let Some(&c) = line.get(at) {
        let next = line.get(at + 1).copied();
        let (text, length) = match c {
            '\\' if next.is_some_and(|c| c.is_ascii_punctuation()) => (&line[at + 1..at + 2], 2),
            '`' => code(&line[at..]),
            '<' => address(&line[at..]).unwrap_or((&line[at..at + 1], 1)),
            '!' | '[' if c == '[' || next == Some('[') => {
                brackets.push(parts.len());
                let length = if c == '[' { 1 } else { 2 };
                // a part of its own, which goes when this is the beginning of a link
                parts.push(Part::Text(line[at..at + length].iter().collect()));
                parts.push(Part::Text(String::new()));
                at += length;
                continue;
            }
            ']' => match (brackets.pop(), target(&line[at + 1..])) {
                (Some(bracket), Some(length)) => {
                    parts[bracket] = Part::Text(String::new());
                    (&line[at..at], 1 + length)
                }
                _ => (&line[at..at + 1], 1),
            },
            '*' | '_' | '~' => {
                let count = run(&line[at..]);
                let before = at.checked_sub(1).map(|at| line[at]);
                parts.push(signs(c, count, before, line.get(at + count).copied()));
                at += count;
                continue;
            }
            _ => (&line[at..at + 1], 1),
        };
        match parts.last_mut() {
            Some(Part::Text(last)) => last.extend(text),
            _ => parts.push(Part::Text(text.iter().collect())),
        }
        at += length;
    }
    parts
}

/// How often the first character is repeated.
fn run(line: &[char]) -> usize {
    line.iter().take_while(|c| **c == line[0]).count()
}

/// What stands between backticks, and the length with them. Without as many at the other end they are text.
fn code(line: &[char]) -> (&[char], usize) {
    let ticks = run(line);
    let mut at = ticks;
    while at < line.len() {
        let length = run(&line[at..]);
        if line[at] == '`' && length == ticks {
            return (&line[ticks..at], at + ticks);
        }
        at += length;
    }
    (&line[..ticks], ticks)
}

/// The address in `<https://example.org>`, and the length with the brackets.
fn address(line: &[char]) -> Option<(&[char], usize)> {
    let end = line.iter().position(|c| *c == '>' || c.is_whitespace()).filter(|end| line[*end] == '>')?;
    let address: String = line[1..end].iter().collect();
    (address.contains("://") || address.starts_with("mailto:")).then_some((&line[1..end], end + 1))
}

/// The length of `(address "title")` at the beginning of `line`, when it is one.
fn target(line: &[char]) -> Option<usize> {
    let skip = |at: usize| at + line[at..].iter().take_while(|c| c.is_whitespace()).count();
    let find = |at: usize, sought: char| line[at..].iter().position(|c| *c == sought).map(|n| at + n + 1);
    if line.first() != Some(&'(') {
        return None;
    }
    let mut at = skip(1);
    if line.get(at) == Some(&'<') {
        at = find(at, '>')?;
    } else {
        let mut open = 0;
        while let Some(c) = line.get(at).filter(|c| !c.is_whitespace()) {
            match c {
                '(' => open += 1,
                ')' if open == 0 => return Some(at + 1),
                ')' => open -= 1,
                _ => {}
            }
            at += 1;
        }
    }
    at = skip(at);
    if let Some(quote) = line.get(at).filter(|c| ['"', '\''].contains(c)) {
        at = skip(find(at + 1, *quote)?);
    }
    (line.get(at) == Some(&')')).then_some(at + 1)
}

/// Signs open or close something by what stands next to them: a word begins behind the one and ends before the other.
fn signs(sign: char, count: usize, before: Option<char>, after: Option<char>) -> Part {
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let begins = !space(after) && (letter(after) || !letter(before));
    let ends = !space(before) && (letter(before) || !letter(after));
    let (opens, closes) = match sign {
        // within a word it is a letter
        '_' => (begins && !letter(before), ends && !letter(after)),
        '~' if count != 2 => (false, false),
        _ => (begins, ends),
    };
    Part::Signs { sign, count, opens, closes }
}

/// Takes away the signs that belong together.
fn pair(parts: &mut [Part]) {
    // the places in `parts` of signs that wait for their other end
    let mut waiting: Vec<(usize, char)> = Vec::new();
    for at in 0..parts.len() {
        let Part::Signs { sign, opens, closes, .. } = parts[at] else { continue };
        while closes && left(parts, at) > 0 {
            let Some(found) = waiting.iter().rposition(|(_, other)| *other == sign) else { break };
            // what waits in between has no other end
            waiting.truncate(found + 1);
            let begin = waiting[found].0;
            let both = left(parts, begin).min(left(parts, at));
            for end in [begin, at] {
                if let Part::Signs { count, .. } = &mut parts[end] {
                    *count -= both;
                }
            }
            if left(parts, begin) == 0 {
                waiting.pop();
            }
        }
        if opens && left(parts, at) > 0 {
            waiting.push((at, sign));
        }
    }
}

fn left(parts: &[Part], at: usize) -> usize {
    match parts[at] {
        Part::Signs { count, .. } => count,
        Part::Text(_) => 0,
    }
}
