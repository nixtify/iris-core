//! Many random steps: undone backwards they give every earlier state again, and undone in any order each undo is
//! either whole or refused.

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
    let ordered = [(Table::Folder, &folders), (Table::Note, &notes), (Table::List, &lists), (Table::Section, &sections), (Table::Task, &tasks)];
    let (table, ids) = ordered[dice.roll(ordered.len())];
    match dice.roll(12) {
        0 => e.insert(Table::Folder, row(json!({"parent_id": maybe(dice, &folders), "name": name}))).map(drop),
        1 | 2 => e.insert(Table::Note, row(json!({"folder_id": maybe(dice, &folders), "title": name, "body": "Hafermilch"}))).map(drop),
        3 => e.insert(Table::List, row(json!({"name": name}))).map(drop),
        4 => {
            let Some(list) = dice.pick(&lists) else { return Ok(()) };
            e.insert(Table::Section, row(json!({"list_id": list, "name": name}))).map(drop)
        }
        5 => {
            let Some(list) = dice.pick(&lists) else { return Ok(()) };
            let new = json!({"list_id": list, "section_id": maybe(dice, &sections), "parent_id": maybe(dice, &tasks), "title": name});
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
