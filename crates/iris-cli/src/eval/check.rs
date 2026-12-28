//! The checks of `[expect]` against the end state of a case. Every object is turned into plain JSON fields first
//! (times as local `YYYY-MM-DDTHH:MM`), so one matching rule serves entries, calls, tools, events and tasks.

use super::case::{Check, Expect, Interims};
use super::world::{kind_word, State};
use crate::lists::Placed;
use serde_json::{json, Value};

/// The result of the checks: how many there were, and what each failed one found.
pub struct Checked {
    pub total: usize,
    pub failures: Vec<String>,
}

/// Runs every check of `expect`. `answer` is the last answer of the model, `done` every tool carried out in the case
/// (`{"id", "args", "result"}` as `agent_turn` reports them).
pub fn evaluate(expect: &Expect, state: &State, answer: &str, done: &[Value]) -> Checked {
    let mut out = Checked { total: 0, failures: Vec::new() };
    out.words("the answer", answer, &expect.answer, &expect.answer_lacks);
    out.one_of("the answer", answer, &expect.answer_one_of);
    let mut entries: Vec<Value> = state
        .entries
        .iter()
        .map(|e| {
            let mut entry = json!({"kind": kind_word(e.kind), "title": e.title, "due": e.due_at.map(|t| state.local(t)), "done": !e.pending, "repeat": e.repeat});
            if let Some(s) = &e.sequence {
                entry["steps"] = s.steps.iter().map(|step| json!({"name": step.name, "seconds": step.duration_ms / 1000, "wait": step.wait})).collect();
                (entry["rounds"], entry["step"]) = (json!(s.rounds), json!(s.at + 1));
            }
            entry
        })
        .collect();
    let notes = crate::notes::all(state.workspace.store()).into_iter();
    entries.extend(notes.map(|(note, body, folder)| json!({"kind": "note", "title": note.title, "folder": folder, "body": body, "tags": note.tags, "pinned": note.pinned})));
    entries.extend(crate::lists::all(state.workspace.store()).iter().map(item));
    let calls: Vec<Value> = state.calls.iter().map(|(action, args)| json!({"action": action, "args": args})).collect();
    let tools: Vec<Value> = done.iter().map(|d| json!({"id": d["id"], "args": d["args"], "ok": d["result"]["ok"]})).collect();
    let events: Vec<Value> = state.events.iter().map(|e| json!({"title": e.title, "start": state.local(e.start_at), "minutes": e.minutes, "repeat": e.repeat})).collect();
    let tasks: Vec<Value> = state
        .tasks
        .iter()
        .map(|(t, list)| {
            let due = t.due_at.map(|ms| state.local(ms)).map(|d| if t.date_only { d.chars().take(10).collect() } else { d });
            json!({"title": t.title, "due": due, "list": list, "date_only": t.date_only})
        })
        .collect();
    for (name, checks, objects) in [("entry", &expect.entry, &entries), ("call", &expect.call, &calls), ("tool", &expect.tool, &tools), ("event", &expect.event, &events), ("task", &expect.task, &tasks)] {
        for check in checks {
            out.total += 1;
            if let Err(e) = one(name, check, objects) {
                out.failures.push(e);
            }
        }
    }
    out
}

/// An item of a list. `due` is a day, or a day and a time as they were written.
fn item(placed: &Placed) -> Value {
    let (item, content) = (&placed.line.item, &placed.line.item.content);
    let due = content.due.as_ref().map(|due| due.time.as_ref().map_or(due.date.clone(), |at| format!("{}T{}", due.date, at.time)));
    json!({
        "kind": "list_item", "title": content.title, "list": placed.list, "section": placed.section, "done": item.completed_at.is_some(),
        "quantity": content.quantity, "unit": content.unit, "remark": content.remark, "due": due, "priority": content.priority,
        "description": content.description, "tags": placed.line.tags, "subtask": item.parent_id.is_some(),
    })
}

impl Checked {
    /// Checks that the case took no more model rounds than `max`, when it sets a limit.
    pub fn rounds(&mut self, max: Option<usize>, rounds: usize) {
        let Some(max) = max else { return };
        self.total += 1;
        if rounds > max {
            self.failures.push(format!("{rounds} model rounds, expected at most {max}"));
        }
    }

    /// Checks what Iris said before the answer of turn `n`: how many sentences, and that none contains a word of `lack`.
    pub fn interims(&mut self, n: usize, said: &[String], limits: Option<Interims>, lack: &[String]) {
        if let Some(Interims { min, max }) = limits {
            self.total += 1;
            if !(min..=max).contains(&said.len()) {
                self.failures.push(format!("turn {n}: {} sentences before the answer, expected {min} to {max}: {said:?}", said.len()));
            }
        }
        if !lack.is_empty() {
            self.words(&format!("a sentence before the answer of turn {n}"), &said.join(" "), &[], lack);
        }
    }

    /// Checks that `answer` contains each of `must` and none of `lacks`, case aside. `which` names the answer.
    pub fn words(&mut self, which: &str, answer: &str, must: &[String], lacks: &[String]) {
        let lower = answer.to_lowercase();
        for word in must {
            self.total += 1;
            if !lower.contains(&word.to_lowercase()) {
                self.failures.push(format!("{which} does not contain {word:?}: {answer:?}"));
            }
        }
        for word in lacks {
            self.total += 1;
            if lower.contains(&word.to_lowercase()) {
                self.failures.push(format!("{which} contains {word:?}: {answer:?}"));
            }
        }
    }

    /// Checks that `answer` contains at least one word of each group, case aside. A group is one check.
    pub fn one_of(&mut self, which: &str, answer: &str, groups: &[Vec<String>]) {
        let lower = answer.to_lowercase();
        for group in groups {
            self.total += 1;
            if !group.iter().any(|word| lower.contains(&word.to_lowercase())) {
                self.failures.push(format!("{which} contains none of {group:?}: {answer:?}"));
            }
        }
    }
}

fn one(name: &str, check: &Check, objects: &[Value]) -> Result<(), String> {
    let want = Value::Object(check.fields.clone());
    let found = objects.iter().filter(|o| matches(&want, o)).count();
    let ok = match check.count {
        Some(n) => found == n,
        None => found > 0,
    };
    if ok {
        return Ok(());
    }
    let expected = check.count.map_or_else(|| "at least 1".to_string(), |n| n.to_string());
    Err(format!("{name} {want}: {found} match, expected {expected}; there are {}", Value::Array(objects.to_vec())))
}

/// Whether `have` matches what a check wants: `{"contains": "text"}` any value that contains the text (case does not
/// matter), an object the fields it names, an array element by element, a number the same number, anything else
/// itself.
pub fn matches(want: &Value, have: &Value) -> bool {
    match want {
        Value::Object(w) if w.len() == 1 && w.get("contains").is_some_and(Value::is_string) => {
            let needle = w["contains"].as_str().unwrap_or_default().to_lowercase();
            match have {
                Value::Null => false,
                Value::String(s) => s.to_lowercase().contains(&needle),
                other => other.to_string().to_lowercase().contains(&needle),
            }
        }
        Value::Object(w) => have.as_object().is_some_and(|h| w.iter().all(|(k, v)| h.get(k).is_some_and(|x| matches(v, x)))),
        Value::Array(w) => have.as_array().is_some_and(|h| h.len() == w.len() && w.iter().zip(h).all(|(a, b)| matches(a, b))),
        Value::Number(n) => have.as_f64().is_some_and(|h| n.as_f64() == Some(h)),
        other => other == have,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::case::Case;
    use iris_core::ExternalEvent;

    #[test]
    fn values_match_by_contains_by_fields_and_by_number() {
        let have = json!({"action": "school.homework", "args": {"days": 1, "subject": "Mathe"}});
        assert!(matches(&json!({"action": "school.homework"}), &have));
        assert!(matches(&json!({"args": {"days": 1.0}}), &have), "1 and 1.0 are the same number");
        assert!(matches(&json!({"args": {"subject": {"contains": "math"}}}), &have));
        assert!(!matches(&json!({"args": {"subject": "mathe"}}), &have), "an exact value is exact");
        assert!(!matches(&json!({"args": {"date": {"contains": "2026"}}}), &have), "a missing field matches nothing");
        assert!(matches(&json!({"items": ["Milch", {"contains": "eier"}]}), &json!({"items": ["Milch", "6 Eier"]})));
        assert!(!matches(&json!({"items": ["Milch"]}), &json!({"items": ["Milch", "Eier"]})));
    }

    #[test]
    fn sentences_before_the_answer_are_counted_and_searched() {
        let failures = |said: &[&str], min, max| {
            let mut checked = Checked { total: 0, failures: Vec::new() };
            let said: Vec<String> = said.iter().map(|s| s.to_string()).collect();
            checked.interims(1, &said, Some(Interims { min, max }), &["erledigt".into()]);
            assert_eq!(checked.total, 2);
            checked.failures.len()
        };
        assert_eq!(failures(&["Ich sehe nach."], 1, 2), 0);
        assert_eq!(failures(&[], 0, 0), 0);
        assert_eq!(failures(&[], 1, 2), 1);
        assert_eq!(failures(&["Ich stelle den Timer.", "Schon erledigt."], 0, 0), 2);
    }

    #[test]
    fn an_answer_needs_one_word_of_each_group() {
        let case = Case::parse("[[turn]]\nsay = \"x\"\n[expect]\nanswer_one_of = [[\"10 Min\", \"zehn Min\"], [\"16 Uhr\", \"16:00\"]]").unwrap();
        let state = State::new(case.world).unwrap();
        let run = |answer: &str| evaluate(&case.expect, &state, answer, &[]);
        for answer in ["10 Minuten, bis 16 Uhr.", "Zehn Minuten, bis 16:00 Uhr."] {
            let r = run(answer);
            assert_eq!((r.total, r.failures), (2, Vec::new()), "{answer}");
        }
        let r = run("Zehn Minuten.");
        assert_eq!(r.failures, ["the answer contains none of [\"16 Uhr\", \"16:00\"]: \"Zehn Minuten.\""]);
        assert_eq!(run("Fertig.").failures.len(), 2);
    }

    #[test]
    fn the_checks_find_what_is_there_and_name_what_is_not() {
        let case = Case::parse(
            r#"
[[turn]]
say = "x"
[expect]
answer = ["Freitag"]
answer_lacks = ["Montag"]
[[expect.event]]
title = { contains = "zähne" }
start = "2026-11-20T09:00"
[[expect.event]]
start = "2026-11-20T10:00"
count = 0
[[expect.call]]
action = "calendar.show"
"#,
        )
        .unwrap();
        let mut state = State::new(case.world).unwrap();
        let at = crate::eval::world::local_ms("2026-11-20T09:00", "Europe/Berlin").unwrap();
        state.events.push(ExternalEvent { title: "Zähne putzen".into(), start_at: at, minutes: 15, repeat: String::new() });
        let r = evaluate(&case.expect, &state, "Am Freitag um neun.", &[]);
        assert_eq!(r.total, 5);
        assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
        assert!(r.failures[0].starts_with("call {\"action\":\"calendar.show\"}: 0 match"), "{}", r.failures[0]);
        state.events[0].start_at = at + 3_600_000;
        let r = evaluate(&case.expect, &state, "Am Montag.", &[]);
        assert_eq!(r.failures.len(), 5, "{:?}", r.failures);
    }
}
