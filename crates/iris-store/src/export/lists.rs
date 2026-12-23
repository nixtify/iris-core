//! Each list as a file with its items to tick, for reading: an import leaves these files out.

use super::fields::Fields;
use super::markdown::{escape, quote};
use super::names;
use super::{File, Words};
use crate::lists::{contents, list, place, Due, Line, List, Listing};
use crate::refusal::Result;
use crate::workspace::Reader;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;

/// Signs for low, medium and high, as the Tasks plugin of Obsidian writes them.
const PRIORITIES: [(i64, &str); 3] = [(1, "🔽"), (2, "🔼"), (3, "⏫")];
const DUE: &str = "📅";
const PLACE: &str = "📍";

/// The files below `root`, the directory of the lists.
pub(super) fn files(r: &Reader, root: &str, words: &Words, zone: &TimeZone) -> Result<Vec<File>> {
    let mut lists = list::all(r)?;
    lists.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
    let writer = Writer {
        places: place::all(r)?.into_iter().map(|place| (place.id, place.details.name)).collect(),
        decimal: words.decimal,
        zone,
    };
    let names = names::assign(lists.iter().map(|list| (list.name.as_str(), ".md")), words.untitled);
    lists.iter().zip(names).map(|(list, name)| Ok(File { path: format!("{root}/{name}"), content: writer.file(&contents(r, &list.id, zone, None)?) })).collect()
}

struct Writer<'a> {
    /// Names by id.
    places: BTreeMap<String, String>,
    decimal: &'a str,
    zone: &'a TimeZone,
}

impl Writer<'_> {
    fn file(&self, Listing { list, items, sections }: &Listing) -> String {
        let mut out = head(list);
        self.block(&mut out, items);
        for (section, items) in sections {
            out += &format!("\n## {}\n", escape(&section.name));
            self.block(&mut out, items);
        }
        out
    }

    fn block(&self, out: &mut String, lines: &[Line]) {
        if !lines.is_empty() {
            out.push('\n');
        }
        for line in lines {
            let indent = "  ".repeat(line.depth);
            let done = if line.item.completed_at.is_some() { 'x' } else { ' ' };
            *out += &format!("{indent}- [{done}] {}\n", self.item(line));
            // a quote ends with its last line, so a code block that is never closed cannot swallow what follows
            *out += &quote(&line.item.content.description, &format!("{indent}  "));
        }
    }

    /// What is set, in one line: "1,5 kg Mehl (Type 405) #Backen 📍 Wochenmarkt ⏫ 📅 2026-12-24".
    fn item(&self, line: &Line) -> String {
        let content = &line.item.content;
        let mut parts = Vec::new();
        parts.extend(content.quantity.map(|quantity| quantity.to_string().replace('.', self.decimal)));
        parts.extend(Some(escape(&content.unit)).filter(|unit| !unit.is_empty()));
        parts.push(escape(&content.title));
        parts.extend(Some(escape(&content.remark)).filter(|remark| !remark.is_empty()).map(|remark| format!("({remark})")));
        parts.extend(line.tags.iter().map(|tag| format!("#{}", escape(&tag.split_whitespace().collect::<Vec<_>>().join("_")))));
        parts.extend(content.place_id.as_ref().and_then(|id| self.places.get(id)).map(|name| format!("{PLACE} {}", escape(name))));
        parts.extend(PRIORITIES.iter().find(|(priority, _)| *priority == content.priority).map(|(_, sign)| sign.to_string()));
        parts.extend(content.due.as_ref().map(|due| self.due(due)));
        parts.join(" ")
    }

    /// The time as it was written, with its zone when that is not where the person is.
    fn due(&self, due: &Due) -> String {
        match &due.time {
            None => format!("{DUE} {}", due.date),
            Some(at) if self.zone.iana_name() == Some(&at.zone) => format!("{DUE} {} {}", due.date, at.time),
            Some(at) => format!("{DUE} {} {} ({})", due.date, at.time, at.zone),
        }
    }
}

fn head(list: &List) -> String {
    Fields::default()
        .text("kind", "list")
        .text("id", &list.id)
        .text("title", &list.name)
        .text("color", &list.color)
        .moment("created", list.created_at)
        .moment("modified", list.modified_at)
        .front_matter()
}
