//! Random drafts beside random work of the person. What must come out is worked out from the three states of the
//! workspace (before, in the draft, by hand), not from the journal.

use super::super::random::{change, rows, scribble, tag, Dice, Rows};
use super::*;
use crate::workspace::check;
use std::collections::BTreeSet;

pub(super) fn mix(e: &mut Edit, dice: &mut Dice) -> Result<()> {
    match dice.roll(6) {
        0 => tag(e, dice),
        1 | 2 => scribble(e, dice),
        3 | 4 => {
            // few folders and few names, so that two hands often want the same
            let folders: Vec<String> = e.rows("SELECT id FROM folder ORDER BY id", [], |r| r.get(0))?;
            let name = format!("F{}", dice.roll(9));
            match (dice.roll(5), dice.pick(&folders)) {
                (0, _) | (_, None) => folder(e, &format!("{:08x}", dice.roll(1 << 32)), None).and_then(|id| set(e, Table::Folder, &id, json!({"name": name}))),
                (1, Some(id)) => set(e, Table::Folder, &id, json!({"name": name})),
                (2, Some(id)) => set(e, Table::Folder, &id, json!({"parent_id": dice.pick(&folders)})),
                (3, Some(id)) => e.delete(Table::Folder, &id),
                (_, Some(id)) => {
                    let notes: Vec<String> = e.rows("SELECT id FROM note ORDER BY id", [], |r| r.get(0))?;
                    dice.pick(&notes).map_or(Ok(()), |note| set(e, Table::Note, &note, json!({"folder_id": id})))
                }
            }
        }
        _ => change(e, dice),
    }
}

/// Runs up to `count` changes with `edit`. Some are refused, which is fine as long as nothing else goes wrong.
pub(super) fn run(f: &Fixture, dice: &mut Dice, count: usize, edit: impl Fn(&mut Dice) -> Result<()>) {
    for _ in 0..dice.roll(count + 1) {
        f.pass(1_000);
        match edit(dice) {
            Ok(()) | Err(Error::Refused(_)) => {}
            Err(other) => panic!("{other}"),
        }
    }
}

/// A small world: whoever changes something in it is likely to meet the other.
pub(super) fn started(seed: u64) -> (Fixture, Dice) {
    let f = filled();
    f.user(|e| {
        (0..3).try_for_each(|n| folder(e, &format!("F{n}"), None).map(drop))?;
        note(e, "n0", Some("F0"))?;
        note(e, "n1", None)?;
        task(e, "Brot", "Einkauf", None, None)
    });
    (f, Dice(seed))
}

fn order(ws: &Workspace) -> BTreeMap<String, Vec<String>> {
    picture(ws).1
}

fn assert_rules(f: &Fixture) {
    let everything = picture(f).0.into_keys().collect();
    assert_eq!(f.read(|r| check::problems(r, &everything)).unwrap(), []);
    assert_sound(&f.raw());
}

/// `now` with what was done between `base` and `made`. The second part are the rows of that which are in the way: not
/// as in `base` any more, as far as `made` changed them. Those keep what they are.
fn merged(base: &Rows, made: &Rows, now: &Rows) -> (Rows, BTreeSet<(Table, String)>) {
    let (mut out, mut against) = (now.clone(), BTreeSet::new());
    let tag_gone = |row: &Row| row.get("tag_id").is_some_and(|tag| !now.contains_key(&(Table::Tag, tag.as_str().unwrap().into())));
    for key in base.keys().chain(made.keys()).collect::<BTreeSet<_>>() {
        let fits = match (base.get(key), made.get(key)) {
            (Some(before), Some(after)) if before == after => true,
            (Some(before), Some(after)) => {
                let changed: Vec<&String> = after.keys().filter(|c| before[*c] != after[*c]).collect();
                match out.get_mut(key) {
                    Some(row) if changed.iter().all(|c| row[*c] == before[*c]) => {
                        changed.iter().for_each(|c| drop(row.insert(c.to_string(), after[*c].clone())));
                        true
                    }
                    _ => false,
                }
            }
            (None, Some(after)) => out.insert(key.clone(), after.clone()).is_none(),
            (Some(before), None) => match out.get(key) {
                Some(row) if row == before => out.remove(key).is_some(),
                None => key.0 == Table::Tag || tag_gone(before),
                Some(_) => false,
            },
            (None, None) => unreachable!(),
        };
        if !fits {
            against.insert(key.clone());
        }
    }
    (out, against)
}

#[test]
fn alone_a_draft_lands_exactly_as_it_was_shown() {
    for seed in 1..60 {
        let (f, mut dice) = started(seed);
        let (start, start_order) = (rows(&f), order(&f));
        let step = begin_step(&f);
        run(&f, &mut dice, 6, |dice| f.edit(&step, |e| mix(e, dice)));
        let draft = f.begin_draft(&step, None).unwrap();
        assert_eq!((rows(&f), order(&f)), (start.clone(), start_order.clone()), "seed {seed}");
        let open = f.open_draft(&draft.id).unwrap();
        run(&f, &mut dice, 40, |dice| open.edit(|e| mix(e, dice)));
        let shown = (rows(&open.copy), order(&open.copy));
        assert_sound(&open.copy.lock());
        f.freeze_draft(&draft.id).unwrap();
        let undoable = f.commit_draft(&draft.id, 1).unwrap();
        assert_eq!((rows(&f), order(&f)), shown, "seed {seed}");
        assert_no_trace(&f);
        if undoable {
            let undone = f.undo(&step).unwrap();
            assert_eq!((rows(&f), order(&f)), (start, start_order), "seed {seed}");
            f.undo(&undone.by).unwrap();
            assert_eq!((rows(&f), order(&f)), shown, "seed {seed}");
        }
    }
}

#[test]
fn beside_a_second_hand_a_draft_lands_whole_or_not_at_all() {
    let (mut landed, mut beside, mut changed, mut rules) = (0, 0, 0, 0);
    for seed in 100..190 {
        let (f, mut dice) = started(seed);
        let base = rows(&f);
        let step = begin_step(&f);
        run(&f, &mut dice, 3, |dice| f.edit(&step, |e| mix(e, dice)));
        let draft = f.begin_draft(&step, None).unwrap();
        let open = f.open_draft(&draft.id).unwrap();
        run(&f, &mut dice, 8, |dice| open.edit(|e| mix(e, dice)));
        let made = rows(&open.copy);
        f.freeze_draft(&draft.id).unwrap();
        run(&f, &mut dice, 6, |dice| f.try_step(Origin::User, |e| mix(e, dice)).map(drop));
        let (now, before) = (rows(&f), picture(&f));
        let (expected, against) = merged(&base, &made, &now);
        match f.commit_draft(&draft.id, 1) {
            Ok(_) => {
                assert!(against.is_empty(), "seed {seed}: {against:?}");
                assert_eq!(rows(&f), expected, "seed {seed}");
                assert_no_trace(&f);
                landed += 1;
                beside += usize::from(now != base && made != base);
            }
            Err(Error::Draft(DraftFault::Conflicts { rows: problems, total })) => {
                assert_eq!(picture(&f), before, "seed {seed}");
                assert!(total > 0 && f.draft().unwrap().is_some());
                assert!(total <= 20, "the test looks at all of them");
                // a link goes by its owner, which may be named for a reason of its own
                let owner = |(table, id): &(Table, String)| match table {
                    Table::NoteTag => (Table::Note, table.key_of(id).unwrap().remove(0)),
                    _ => (*table, id.clone()),
                };
                let named: BTreeSet<(Table, String)> = problems.iter().map(|p| (p.table, p.id.clone())).collect();
                let missed: Vec<_> = against.iter().map(owner).filter(|row| !named.contains(row)).collect();
                assert_eq!(missed, [], "seed {seed}: {problems:?}");
                // the rows here have no place, so they do not tell that the draft had moved one that is gone
                let moved = |p: &Problem| !now.contains_key(&(p.table, p.id.clone())) && base.contains_key(&(p.table, p.id.clone()));
                let unexpected = |p: &&Problem| p.reason == Reason::Changed && !against.iter().any(|row| owner(row) == (p.table, p.id.clone()));
                let wrongly = problems.iter().filter(unexpected).filter(|p| !moved(p));
                assert_eq!(wrongly.count(), 0, "seed {seed}: {problems:?} {against:?}");
                if against.is_empty() { rules += 1 } else { changed += 1 }
            }
            Err(other) => panic!("seed {seed}: {other}"),
        }
        assert_rules(&f);
    }
    assert!(landed > 20 && beside > 10 && changed > 10 && rules > 3, "{landed} landed, {beside} beside, {changed} changed, {rules} rules");
}

#[test]
fn what_comes_back_never_overwrites_and_never_breaks_a_rule() {
    let (mut whole, mut partly) = (0, 0);
    for seed in 200..290 {
        let (f, mut dice) = started(seed);
        let base = rows(&f);
        let step = begin_step(&f);
        run(&f, &mut dice, 12, |dice| f.edit(&step, |e| mix(e, dice)));
        let (made, made_order) = (rows(&f), order(&f));
        let draft = f.begin_draft(&step, None).unwrap();
        let alone = dice.roll(3) == 0;
        if !alone {
            run(&f, &mut dice, 12, |dice| f.try_step(Origin::User, |e| mix(e, dice)).map(drop));
        }
        let now = rows(&f);
        let (expected, against) = merged(&base, &made, &now);
        let f = if seed % 2 == 0 { f.restart() } else { f };
        let changes = if seed % 2 == 0 { f.draft_notices().unwrap().remove(0).changes } else { f.abort_draft(&draft.id).unwrap() };
        let after = rows(&f);
        if alone {
            assert_eq!((&after, order(&f), changes.missing.len()), (&made, made_order, 0), "seed {seed}");
        }
        if changes.missing.is_empty() {
            assert!(against.is_empty(), "seed {seed}: {against:?}");
            assert_eq!(after, expected, "seed {seed}");
            whole += 1;
        } else {
            // each row is as the person left it, or with the whole change of the step in it
            for key in now.keys().chain(expected.keys()).chain(after.keys()) {
                let row = after.get(key);
                assert!(row == now.get(key) || !against.contains(key) && row == expected.get(key), "seed {seed}: {key:?}");
            }
            partly += 1;
        }
        assert_no_trace(&f);
        assert_rules(&f);
    }
    assert!(whole > 30 && partly > 10, "{whole} whole, {partly} partly");
}
