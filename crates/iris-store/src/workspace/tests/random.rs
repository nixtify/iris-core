//! Many random steps: undone backwards they give every earlier state again, and undone in any order each undo is
//! either whole or refused. With a second hand that writes in between, an undo takes back the step and nothing else.

use super::*;

/// A small generator with a fixed seed, so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    fn pick(&mut self, from: &[String]) -> Option<String> {
        (!from.is_empty()).then(|| from[self.roll(from.len())].clone())
    }
}

/// One random change. Many are refused (a cycle, a folder in use); those must leave nothing behind.
fn change(e: &mut Edit, dice: &mut Dice) -> Result<()> {
    let all = |table: Table| e.rows(&format!("SELECT id FROM {} ORDER BY id", table.name()), [], |r| r.get::<_, String>(0));
    let (folders, notes, lists, sections, tasks) = (all(Table::Folder)?, all(Table::Note)?, all(Table::List)?, all(Table::Section)?, all(Table::Task)?);
    let maybe = |dice: &mut Dice, from: &[String]| if dice.roll(3) == 0 { None } else { dice.pick(from) };
    let name = format!("Name {}", dice.roll(60));
    // not a random UUID, because the ids decide what the dice pick
    let new = format!("{:08x}", dice.roll(1 << 32));
    let ordered = [(Table::Folder, &folders), (Table::Note, &notes), (Table::List, &lists), (Table::Section, &sections), (Table::Task, &tasks)];
    let (table, ids) = ordered[dice.roll(ordered.len())];
    match dice.roll(12) {
        0 => e.insert(Table::Folder, row(json!({"id": new, "parent_id": maybe(dice, &folders), "name": name}))).map(drop),
        1 | 2 => e.insert(Table::Note, row(json!({"id": new, "folder_id": maybe(dice, &folders), "title": name, "body": "Hafermilch"}))).map(drop),
        3 => e.insert(Table::List, row(json!({"id": new, "name": name}))).map(drop),
        4 => {
            let Some(list) = dice.pick(&lists) else { return Ok(()) };
            e.insert(Table::Section, row(json!({"id": new, "list_id": list, "name": name}))).map(drop)
        }
        5 => {
            let Some(list) = dice.pick(&lists) else { return Ok(()) };
            let new = json!({"id": new, "list_id": list, "section_id": maybe(dice, &sections), "parent_id": maybe(dice, &tasks), "title": name});
            e.insert(Table::Task, row(new)).map(drop)
        }
        6 => {
            let Some(note) = dice.pick(&notes) else { return Ok(()) };
            set(e, Table::Note, &note, json!({"folder_id": maybe(dice, &folders), "title": name}))
        }
        7 => {
            let Some(folder) = dice.pick(&folders) else { return Ok(()) };
            set(e, Table::Folder, &folder, json!({"parent_id": maybe(dice, &folders), "name": name}))
        }
        8 => {
            let Some(task) = dice.pick(&tasks) else { return Ok(()) };
            set(e, Table::Task, &task, json!({"section_id": maybe(dice, &sections), "parent_id": maybe(dice, &tasks)}))
        }
        9 => match dice.pick(ids) {
            Some(id) => e.delete(table, &id),
            None => Ok(()),
        },
        _ => {
            let (Some(id), Some(other)) = (dice.pick(ids), dice.pick(ids)) else { return Ok(()) };
            let slot = [Slot::First, Slot::Last, Slot::After(&other)][dice.roll(3)];
            match e.reorder(table, &id, slot) {
                Err(Error::NoRow { .. }) => Ok(()), // no sibling
                done => done,
            }
        }
    }
}

/// Runs `count` random steps and returns those that changed something, each with the state before it.
fn play(f: &Fixture, dice: &mut Dice, count: usize) -> Vec<(String, Picture)> {
    let mut steps = Vec::new();
    for _ in 0..count {
        f.pass(1_000);
        let before = picture(f);
        let step = f.begin_step(Origin::Agent, None, "").unwrap();
        for _ in 0..=dice.roll(4) {
            let state = picture(f);
            match f.edit(&step, |e| change(e, dice)) {
                Ok(()) => {}
                Err(Error::Refused(problems)) => {
                    assert!(!problems.is_empty());
                    assert_eq!(picture(f), state, "a refused change left something");
                }
                Err(other) => panic!("{other}"),
            }
        }
        if f.end_step(&step).unwrap() {
            steps.push((step, before));
        }
    }
    steps
}

#[test]
fn undone_backwards_every_earlier_state_comes_back() {
    for seed in [1, 2, 3] {
        let f = fixture();
        let steps = play(&f, &mut Dice(seed), 90);
        assert!(steps.len() > 50, "{} steps", steps.len());
        for (step, before) in steps.iter().rev() {
            f.undo(step).unwrap();
            assert_eq!(&picture(&f), before, "seed {seed}");
        }
        assert_sound(&f.raw());
    }
}

#[test]
fn undone_in_any_order_each_step_goes_whole_or_not_at_all() {
    let (mut done, mut refused) = (0, 0);
    for seed in [4, 5, 6] {
        let f = fixture();
        let mut dice = Dice(seed);
        let mut steps = play(&f, &mut dice, 90);
        while !steps.is_empty() {
            let (step, _) = steps.swap_remove(dice.roll(steps.len()));
            let before = picture(&f);
            match f.undo(&step) {
                Ok(_) => done += 1,
                Err(Error::Refused(problems)) => {
                    assert!(!problems.is_empty());
                    assert_eq!(picture(&f), before);
                    refused += 1;
                }
                Err(other) => panic!("{other}"),
            }
        }
        // the rules hold for every row, not only for those an undo touched
        let everything = picture(&f).0.into_keys().collect();
        assert_eq!(f.read(|r| super::super::check::problems(r, &everything)).unwrap(), []);
        assert_sound(&f.raw());
    }
    assert!(done > 30 && refused > 30, "{done} done, {refused} refused");
}

type Rows = BTreeMap<(Table, String), Row>;

/// The state right before and right after each write of a step. What the step changed is read off these, not off the
/// journal, so the journal cannot vouch for itself.
struct Watched {
    step: String,
    writes: Vec<(Rows, Rows)>,
}

impl Watched {
    /// What must be there when the step goes back from `now`, or `None` when it must be refused because something the
    /// step wrote is not as it left it. A tag that is gone is as good as taken back, and so are the links to it.
    fn without(&self, mut now: Rows) -> Option<Rows> {
        let tags: std::collections::BTreeSet<String> = now.keys().filter(|key| key.0 == Table::Tag).map(|key| key.1.clone()).collect();
        let excused = |(table, id): &(Table, String), row: &Row| match table {
            Table::NoteTag => !tags.contains(row["tag_id"].as_str().unwrap()),
            Table::Tag => !tags.contains(id),
            _ => false,
        };
        for (before, after) in self.writes.iter().rev() {
            for key in before.keys().chain(after.keys()).collect::<std::collections::BTreeSet<_>>() {
                match (before.get(key), after.get(key)) {
                    (Some(_), Some(after)) if !now.contains_key(key) && excused(key, after) => {}
                    (Some(before), Some(after)) => {
                        for (column, left) in after.iter().filter(|(c, left)| before[*c] != **left) {
                            let value = now.get_mut(key)?.get_mut(column)?;
                            if value != left {
                                return None;
                            }
                            *value = before[column].clone();
                        }
                    }
                    (None, Some(after)) => {
                        match now.remove(key) {
                            Some(row) if row == *after => {}
                            None if excused(key, after) => {}
                            _ => return None,
                        }
                    }
                    (Some(before), None) => {
                        if now.insert(key.clone(), before.clone()).is_some() {
                            return None;
                        }
                    }
                    (None, None) => {}
                }
            }
        }
        Some(now)
    }

    /// Whether a link that the step added, and did not take off again, is gone.
    fn misses_a_link(&self, now: &Rows) -> bool {
        let links = self.writes.iter().flat_map(|(before, after)| after.keys().filter(|key| !before.contains_key(*key)));
        let took_off = |key| self.writes.iter().any(|(before, after)| before.contains_key(key) && !after.contains_key(key));
        links.filter(|key| key.0 == Table::NoteTag).any(|key| !now.contains_key(key) && !took_off(key))
    }

    /// Whether another hand has changed a row of the step after the step's last write to anything.
    fn written_since(&self, now: &Rows) -> bool {
        let (_, last) = self.writes.last().expect("a kept step has written");
        let changed = |key: &(Table, String)| self.writes.iter().any(|(before, after)| before.get(key) != after.get(key));
        last.iter().any(|(key, row)| changed(key) && now.get(key) != Some(row))
    }
}

/// All rows without `modified_at`, which is no content.
fn rows(f: &Fixture) -> Rows {
    let mut rows = picture(f).0;
    rows.values_mut().for_each(|row| drop(row.remove("modified_at")));
    rows
}

fn new_tag(e: &mut Edit, dice: &mut Dice) -> Result<()> {
    let id = format!("{:08x}", dice.roll(1 << 32));
    e.insert(Table::Tag, row(json!({"id": id, "name": format!("Tag {id}")}))).map(drop)
}

/// Puts a tag on a note or takes it off, and now and then deletes such a note or a tag, or adds or paints a tag.
fn tag(e: &mut Edit, dice: &mut Dice) -> Result<()> {
    let some = |table: Table| e.rows(&format!("SELECT id FROM {} ORDER BY id LIMIT 6", table.name()), [], |r| r.get::<_, String>(0));
    let (tags, notes) = (some(Table::Tag)?, some(Table::Note)?);
    let what = dice.roll(10);
    let (Some(tag), Some(note)) = (dice.pick(&tags), dice.pick(&notes)) else { return new_tag(e, dice) };
    match what {
        0 => new_tag(e, dice),
        1 | 2 => e.delete(Table::Tag, &tag),
        3 | 4 => e.delete(Table::Note, &note),
        5 => set(e, Table::Tag, &tag, json!({"color": (["red", "blue"][dice.roll(2)])})),
        _ if e.get(Table::NoteTag, &link(&note, &tag))?.is_some() => e.delete(Table::NoteTag, &link(&note, &tag)),
        _ => e.insert(Table::NoteTag, row(json!({"note_id": note, "tag_id": tag}))).map(drop),
    }
}

/// Changes a few columns that structure does not depend on, so that steps often meet in one row.
fn scribble(e: &mut Edit, dice: &mut Dice) -> Result<()> {
    let table = [Table::Note, Table::Task][dice.roll(2)];
    let ids: Vec<String> = e.rows(&format!("SELECT id FROM {} ORDER BY id LIMIT 6", table.name()), [], |r| r.get(0))?;
    let Some(id) = dice.pick(&ids) else { return Ok(()) };
    let n = dice.roll(4);
    let day = ["2027-01-01", "2027-01-02"][n % 2];
    let changes = match (table, dice.roll(4)) {
        (_, 0) => json!({"title": format!("Titel {n}")}),
        (Table::Note, 1) => json!({"pinned": n % 2}),
        (Table::Note, _) => json!({"body": format!("Text {n}")}),
        (_, 1) => json!({"priority": n}),
        (_, 2) => json!({"due_date": day, "due_time": null, "due_zone": null}),
        _ => json!({"due_date": day, "due_time": "10:00", "due_zone": "Europe/Berlin"}),
    };
    set(e, table, &id, changes)
}

#[test]
fn with_a_second_hand_an_undo_takes_back_the_step_and_nothing_else() {
    let (mut done, mut beside, mut untagged, mut excused, mut conflicts, mut rules) = (0, 0, 0, 0, 0, 0);
    for seed in 33..41 {
        let f = fixture();
        let mut dice = Dice(seed);
        f.user(|e| (0..8).try_for_each(|n| note(e, &format!("n{n}"), None).map(drop)));
        f.user(|e| list(e, "L").and((0..8).try_for_each(|n| task(e, &format!("t{n}"), "L", None, None).map(drop))));
        let (mut steps, mut times) = (Vec::new(), Vec::new());
        for _ in 0..30 {
            // three hands with a step each take turns
            let mut open = [Origin::Agent, Origin::Agent, Origin::User]
                .map(|origin| Watched { step: f.begin_step(origin, None, "").unwrap(), writes: Vec::new() });
            for _ in 0..8 {
                f.pass(1_000);
                let hand = &mut open[dice.roll(3)];
                let before = rows(&f);
                let written = f.edit(&hand.step, |e| match dice.roll(4) {
                    0 => change(e, &mut dice),
                    1 => tag(e, &mut dice),
                    _ => scribble(e, &mut dice),
                });
                match written {
                    Ok(()) => {
                        let after = rows(&f);
                        let changed = after.iter().filter(|(key, row)| before.get(key) != Some(row));
                        times.extend(changed.map(|(key, _)| (key.clone(), hand.step.clone(), f.now.load(Ordering::Relaxed))));
                        hand.writes.push((before, after));
                    }
                    Err(Error::Refused(_)) => assert_eq!(rows(&f), before),
                    Err(other) => panic!("{other}"),
                }
            }
            for watched in open {
                if f.end_step(&watched.step).unwrap() {
                    steps.push(watched);
                }
            }
            // take back one of the last few, so that some of what it wrote still stands
            let near = steps.len().saturating_sub(5);
            let watched = &steps[near + dice.roll(steps.len() - near)];
            if f.step(&watched.step).unwrap().state == State::Undone {
                continue;
            }
            let (before, now) = (picture(&f), rows(&f));
            let expected = watched.without(now.clone());
            match f.undo(&watched.step) {
                Ok(undone) => {
                    let without = picture(&f);
                    // only links whose tag is gone may stay away, and each of them is named
                    let mut expected = expected.unwrap_or_else(|| panic!("seed {seed}: not refused"));
                    let missing = |key: &(Table, String), row: &Row| {
                        key.0 == Table::NoteTag && !without.0.contains_key(&(Table::Tag, row["tag_id"].as_str().unwrap().into()))
                    };
                    let lost: Vec<String> = undone.lost.iter().map(|lost| link(&lost.id, lost.tag.strip_prefix("Tag ").unwrap())).collect();
                    let left_out: Vec<&String> = expected.iter().filter(|(key, row)| missing(key, row)).map(|(key, _)| &key.1).collect();
                    assert_eq!(lost.iter().collect::<Vec<_>>(), left_out, "seed {seed}");
                    untagged += usize::from(!lost.is_empty());
                    excused += usize::from(watched.misses_a_link(&now));
                    expected.retain(|key, row| !missing(key, row));
                    assert_eq!(rows(&f), expected, "seed {seed}");
                    for (key, row) in without.0.iter().filter(|(_, row)| row.contains_key("modified_at")) {
                        let stands = |step: &str| f.step(step).unwrap().state != State::Undone;
                        let newest = times.iter().rev().find(|(changed, step, _)| changed == key && stands(step));
                        // a tag can be there although the step that added it is undone: its deletion was undone after that
                        let time = newest.map_or(row["created_at"].clone(), |(_, _, time)| json!(time));
                        assert_eq!(row["modified_at"], time, "seed {seed}: {key:?}");
                    }
                    done += 1;
                    // there and back again, and once more
                    let redone = f.undo(&undone.by).unwrap();
                    assert_eq!(picture(&f), before, "seed {seed}");
                    f.undo(&redone.by).unwrap();
                    assert_eq!(picture(&f), without, "seed {seed}");
                    beside += usize::from(watched.written_since(&now));
                }
                Err(Error::Refused(problems)) => {
                    assert_eq!(picture(&f), before);
                    // a conflict is named as one; without one a rule must be the reason
                    let mut conflicting = problems.iter().filter(|p| p.reason == Reason::Changed).peekable();
                    let changed = conflicting.peek().is_some();
                    // the rows here have no place, so they do not tell that the step had moved one that is gone
                    let moved = |p: &Problem| !matches!(p.table, Table::Tag | Table::NoteTag) && !now.contains_key(&(p.table, p.id.clone()));
                    assert_eq!(changed, expected.is_none() || conflicting.any(moved), "seed {seed}: {problems:?}");
                    if changed { conflicts += 1 } else { rules += 1 }
                }
                Err(other) => panic!("{other}"),
            }
        }
        let everything = picture(&f).0.into_keys().collect();
        assert_eq!(f.read(|r| super::super::check::problems(r, &everything)).unwrap(), []);
        assert_sound(&f.raw());
    }
    let counts = format!("{done} done, {beside} beside, {untagged} untagged, {excused} excused, {conflicts} conflicts, {rules} rules");
    assert!(done > 60 && beside > 10 && untagged > 0 && excused > 0 && conflicts > 30 && rules > 0, "{counts}");
}
