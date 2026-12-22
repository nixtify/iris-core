//! Named values at the head of a Markdown file (YAML) and in `.iris.toml`. Every value is written in a form that means
//! the same in both.

use jiff::Timestamp;

#[derive(Default)]
pub(super) struct Fields(Vec<(&'static str, String)>);

impl Fields {
    pub fn text(self, key: &'static str, value: &str) -> Self {
        self.with(key, quoted(value))
    }

    pub fn texts(self, key: &'static str, values: &[String]) -> Self {
        let values: Vec<String> = values.iter().map(|value| quoted(value)).collect();
        self.with(key, format!("[{}]", values.join(", ")))
    }

    pub fn number(self, key: &'static str, value: i64) -> Self {
        self.with(key, value.to_string())
    }

    pub fn flag(self, key: &'static str, value: bool) -> Self {
        self.with(key, value.to_string())
    }

    /// A time in epoch milliseconds, as a date a person can read. One before the year 0 or after 9999 has no such form
    /// and stays the number.
    pub fn moment(self, key: &'static str, ms: i64) -> Self {
        let date = Timestamp::from_millisecond(ms).ok().map(|at| at.to_string()).filter(|date| !date.starts_with('-'));
        self.with(key, date.unwrap_or_else(|| ms.to_string()))
    }

    fn with(mut self, key: &'static str, value: String) -> Self {
        self.0.push((key, value));
        self
    }

    /// The head of a Markdown file. What follows it belongs to the text, from the first byte on.
    pub fn front_matter(&self) -> String {
        format!("---\n{}---\n", self.lines(": "))
    }

    pub fn toml(&self) -> String {
        self.lines(" = ")
    }

    fn lines(&self, between: &str) -> String {
        self.0.iter().map(|(key, value)| format!("{key}{between}{value}\n")).collect()
    }
}

/// A text in double quotes. Characters that YAML or TOML would not take as they are, or read as the end of a line, are
/// written by their number.
fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}') => out += &format!("\\u{:04X}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}
