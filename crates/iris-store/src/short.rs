//! Short ids: the beginning of a row's id that no other row of its table shares. A tool shows these to the model, where
//! a whole id would cost more than the title beside it, and finds the row with them again.
//!
//! A row added later may have the same beginning. Then the short id fits both and is refused; it never means a guess.

use crate::refusal::{Refusal, Result};
use crate::workspace::{Reader, Table};

/// A shorter beginning is not shown and finds nothing: a model that made one up would hit something too easily.
const LEAST: usize = 4;

/// The ids of one table, to shorten several of them.
pub struct Ids(Vec<String>);

impl Ids {
    pub fn of(r: &Reader, table: Table) -> Result<Self> {
        // in the order of bytes, which is that of the comparison below
        Ok(Self(r.rows(&format!("SELECT id FROM {} ORDER BY id", table.name()), [], |r| r.get(0))?))
    }

    /// The shortest beginning of `id` that only this row has. The whole id when it is itself the beginning of another.
    pub fn short<'a>(&self, id: &'a str) -> &'a str {
        let at = self.0.partition_point(|other| other.as_str() < id);
        let before = at.checked_sub(1).and_then(|before| self.0.get(before));
        let after = self.0[at..].iter().find(|other| *other != id);
        // among sorted ids those beside it share the most with it
        let shared = [before, after].into_iter().flatten().map(|other| shared(other, id)).max().unwrap_or_default();
        id.char_indices().nth(LEAST.max(shared + 1)).map_or(id, |(end, _)| &id[..end])
    }

    /// The whole id that `short` begins; `field` is what a refusal names.
    pub fn find(&self, short: &str, field: &str) -> Result<&str> {
        let start = self.0.partition_point(|id| id.as_str() < short);
        let fitting = self.0[start..].iter().take_while(|id| id.starts_with(short)).count();
        let whole = self.0.get(start).filter(|id| *id == short);
        match (whole, fitting) {
            (Some(id), _) => Ok(id),
            (None, 1) if short.chars().count() >= LEAST => Ok(&self.0[start]),
            (None, count) if count > 1 && short.chars().count() >= LEAST => Err(Refusal::Ambiguous { field: field.into(), count }.into()),
            _ => Err(Refusal::not_found(field, short).into()),
        }
    }
}

/// How many characters two ids have in common from the beginning.
fn shared(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refusal::Error;

    fn ids<const N: usize>(ids: [&str; N]) -> Ids {
        let mut ids = ids.map(String::from).to_vec();
        ids.sort();
        Ids(ids)
    }

    fn refusal(result: Result<&str>) -> Refusal {
        match result {
            Err(Error::Refused(refusal)) => refusal,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn a_short_id_is_as_long_as_it_has_to_be() {
        let ids = ids(["3f2a91c0-1", "3f2a91c0-2", "3f2b0000-1", "77aa0000-1", "ab", "äöüßäöüß"]);
        for (id, short) in [
            ("3f2a91c0-1", "3f2a91c0-1"),
            ("3f2a91c0-2", "3f2a91c0-2"),
            ("3f2b0000-1", "3f2b"),
            ("77aa0000-1", "77aa"),
            ("ab", "ab"),
            ("äöüßäöüß", "äöüß"),
        ] {
            assert_eq!(ids.short(id), short);
            assert_eq!(ids.find(short, "id").unwrap(), id);
        }
    }

    #[test]
    fn an_id_that_begins_another_one_is_shown_whole_and_means_itself() {
        let ids = ids(["18c9-1", "18c9-12", "18c9-13"]);
        assert_eq!((ids.short("18c9-1"), ids.short("18c9-12")), ("18c9-1", "18c9-12"));
        assert_eq!(ids.find("18c9-1", "id").unwrap(), "18c9-1");
    }

    #[test]
    fn what_fits_nothing_or_several_is_refused() {
        let ids = ids(["3f2a91c0", "3f2a91d7", "77aa0000"]);
        assert_eq!(refusal(ids.find("3f2a", "after")), Refusal::Ambiguous { field: "after".into(), count: 2 });
        // too short to be more than a guess, although only one fits
        for missing in ["77a", "", "zzzz", "77aa00001"] {
            assert_eq!(refusal(ids.find(missing, "id")), Refusal::not_found("id", missing));
        }
    }

    #[test]
    fn a_row_added_later_makes_a_short_id_fit_both() {
        let before = ids(["3f2a91c0"]);
        let short = before.short("3f2a91c0");
        let after = ids(["3f2a91c0", "3f2a5555"]);
        assert_eq!(refusal(after.find(short, "id")).code(), "ambiguous");
        assert_eq!(after.short("3f2a91c0"), "3f2a9");
    }

    #[test]
    fn every_row_has_one_that_finds_it() {
        let ws = crate::Workspace::in_memory().unwrap();
        let step = ws.begin_step(crate::workspace::Origin::Agent, None, "").unwrap();
        ws.try_edit(&step, |e| {
            for n in 0..300 {
                crate::notes::note::create(e, None, &format!("Notiz {n}"), "")?;
            }
            let ids = Ids::of(e, Table::Note)?;
            for id in &ids.0 {
                assert_eq!(ids.find(ids.short(id), "id")?, id);
                assert!(ids.short(id).len() < 9, "{}", ids.short(id));
            }
            Ok(())
        })
        .unwrap();
    }
}
