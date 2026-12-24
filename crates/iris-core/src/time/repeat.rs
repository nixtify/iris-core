//! How something repeats, and on which days: "jeden Montag und Mittwoch", "jeden Tag außer Sonntag".

use crate::lang::LangPack;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    Weekdays,
    Weekly,
    /// ISO weekdays.
    Days(Vec<u8>),
}

impl Repeat {
    /// The stored form, shared with the Android app's database.
    pub fn code(&self) -> String {
        match self {
            Repeat::Daily => "daily".into(),
            Repeat::Weekdays => "weekdays".into(),
            Repeat::Weekly => "weekly".into(),
            Repeat::Days(d) => format!("days:{}", d.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")),
        }
    }

    /// On `days`, whatever their order: all seven are "daily". `None` without any.
    pub fn on(days: &[u8]) -> Option<Repeat> {
        let days: Vec<u8> = (1..=7).filter(|d| days.contains(d)).collect();
        match days.as_slice() {
            [] => None,
            [1, 2, 3, 4, 5, 6, 7] => Some(Repeat::Daily),
            [1, 2, 3, 4, 5] => Some(Repeat::Weekdays),
            _ => Some(Repeat::Days(days)),
        }
    }

    /// Its ISO weekdays; none for "weekly", which means the day of the date beside it.
    pub fn days(&self) -> Vec<u8> {
        match self {
            Repeat::Daily => (1..=7).collect(),
            Repeat::Weekdays => (1..=5).collect(),
            Repeat::Weekly => Vec::new(),
            Repeat::Days(days) => days.clone(),
        }
    }

    /// Both together: "werktags und samstags". What says no days ("wöchentlich") adds none.
    pub(super) fn and(&self, more: &Repeat) -> Repeat {
        Repeat::on(&[self.days(), more.days()].concat()).unwrap_or(Repeat::Weekly)
    }

    /// The same without `left_out`, `None` when that leaves no day or it says no days ("weekly").
    pub(super) fn without(&self, left_out: &[u8]) -> Option<Repeat> {
        Repeat::on(&self.days().into_iter().filter(|d| !left_out.contains(d)).collect::<Vec<_>>())
    }

    /// As it is said to the user: "täglich", "täglich außer Sonntag", "jeden Montag und Mittwoch".
    pub fn spoken(&self, lang: &LangPack) -> String {
        let named = |days: &[u8]| {
            let names: Vec<&str> = days.iter().filter_map(|d| lang.format.weekday_names.get((*d as usize).checked_sub(1)?).map(String::as_str)).collect();
            match names.as_slice() {
                [head @ .., last] if !head.is_empty() => format!("{} {} {last}", head.join(", "), lang.format.list_and),
                _ => names.concat(),
            }
        };
        match self {
            Repeat::Days(days) if days.len() > 4 => {
                let missing: Vec<u8> = (1..=7).filter(|d| !days.contains(d)).collect();
                lang.messages.get("repeat.daily_except", &[("days", &named(&missing))])
            }
            Repeat::Days(days) => lang.messages.get("repeat.days", &[("days", &named(days))]),
            other => lang.messages.get(&format!("repeat.{}", other.code()), &[]),
        }
    }
}
