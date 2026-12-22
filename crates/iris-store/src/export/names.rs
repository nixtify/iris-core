//! Names of files and directories, made from titles that may contain anything. The rules, with their reasons, are in
//! `README.md` next to this file.

use crate::text::{breaks_line, fold_name, is_blank, reverses_text};
use std::collections::{BTreeMap, BTreeSet};

/// The longest name in bytes, with its number and its extension.
const MAX: usize = 120;

/// Names Windows keeps for devices, whatever the case and whatever follows a dot. Those with a number are in
/// [`is_device`].
const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// A name for each title with its extension, for one directory: no two are the same, also where upper and lower case do
/// not count. Whoever comes first keeps the plain name, the others get a number.
pub(super) fn assign<'a>(wanted: impl IntoIterator<Item = (&'a str, &'a str)>, untitled: &str) -> Vec<String> {
    let wanted: Vec<(String, &str)> = wanted.into_iter().map(|(title, extension)| (stem(title, untitled, MAX - extension.len()), extension)).collect();
    let mut taken = BTreeSet::new();
    // every plain name first, so that a number is never one that some title has by itself
    let plain: Vec<bool> = wanted.iter().map(|(stem, extension)| taken.insert(key(&format!("{stem}{extension}")))).collect();
    let mut next: BTreeMap<String, usize> = BTreeMap::new();
    let names = wanted.iter().zip(plain).map(|((stem, extension), plain)| {
        if plain {
            return format!("{stem}{extension}");
        }
        let n = next.entry(key(&format!("{stem}{extension}"))).or_insert(1);
        loop {
            *n += 1;
            let end = format!(" ({n}){extension}");
            let name = format!("{}{end}", cut(stem, MAX - end.len()));
            if taken.insert(key(&name)) {
                return name;
            }
        }
    });
    names.collect()
}

/// The name for a title, of at most `max` bytes and without an extension.
fn stem(title: &str, untitled: &str, max: usize) -> String {
    let name = [title, untitled].into_iter().map(|text| clean(text, max)).find(|name| !name.is_empty());
    name.unwrap_or_else(|| "_".into())
}

/// Empty when there is nothing one could see.
fn clean(title: &str, max: usize) -> String {
    if title.chars().all(is_blank) {
        return String::new();
    }
    let allowed: String = title.chars().map(|c| if is_forbidden(c) { '_' } else { c }).collect();
    let name = cut(&without_dots(trim_end(allowed.trim_start())), max).to_string();
    let device = name.split('.').next().unwrap_or_default().trim_end().len();
    if !is_device(&name[..device]) {
        return name;
    }
    cut(&format!("{}_{}", &name[..device], &name[device..]), max).to_string()
}

/// A dot in front would hide the file, and several in a row may be taken for the way out of the directory.
fn without_dots(name: &str) -> String {
    let mut out = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let mut dots = 0;
        while c == '.' && chars.next_if_eq(&'.').is_some() {
            dots += 1;
        }
        out.push(if dots > 0 || (c == '.' && out.is_empty()) { '_' } else { c });
    }
    out
}

/// The part of `name` that fits into `max` bytes.
fn cut(name: &str, max: usize) -> &str {
    let end = (0..=max.min(name.len())).rev().find(|end| name.is_char_boundary(*end)).unwrap_or_default();
    trim_end(&name[..end])
}

/// Windows drops dots and spaces at the end.
fn trim_end(name: &str) -> &str {
    name.trim_end_matches(|c: char| c == '.' || c.is_whitespace())
}

fn is_forbidden(c: char) -> bool {
    matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || breaks_line(c) || reverses_text(c)
}

fn is_device(name: &str) -> bool {
    let name = name.to_uppercase();
    let numbered = ["COM", "LPT"].iter().find_map(|port| name.strip_prefix(port));
    DEVICES.contains(&name.as_str()) || numbered.is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
}

/// Two names with the same key may be one file on some system. The Turkish "ı" and "İ" are letters of their own for
/// [`fold_name`], but not for every file system.
fn key(name: &str) -> String {
    fold_name(name).replace('ı', "i").replace("i\u{307}", "i")
}

#[cfg(test)]
mod tests;
