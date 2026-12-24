//! Two confirmations at once, as it will be when a draft can wait beside a single action.

use super::*;
use crate::agent::tests::{asking_session, NOW};

fn desk_with(actions: &[(&str, Risk, Value)]) -> (Desk, Vec<Question>) {
    let desk = Desk::default();
    let mut open = Vec::new();
    for (id, risk, args) in actions {
        let checked = Checked { id: id.to_string(), args: args.as_object().unwrap().clone(), target: None };
        let (session, call) = asking_session();
        // what was open is put aside, so that the next one does not close it
        let before = std::mem::take(&mut desk.papers().open);
        desk.open(Asking { checked, risk: *risk, consent: None, found: false }, session, call, NOW);
        let mut p = desk.papers();
        let new = std::mem::replace(&mut p.open, before);
        p.open.iter_mut().for_each(|o| o.question.asked = false);
        p.open.extend(new);
        open = p.open.iter().map(|o| o.question.clone()).collect();
    }
    (desk, open)
}

fn yes(q: &Question) -> Decide {
    Decide { id: q.id.clone(), decision: Decision::Yes, named: Some(q.action.clone()) }
}

#[test]
fn a_yes_that_fits_two_is_asked_about_unless_one_of_them_was_asked() {
    let two = [("note.remove", Risk::Delete, json!({"text": "Milch"})), ("reminder.delete", Risk::Delete, json!({"title": "Müll"}))];
    let (desk, open) = desk_with(&two);
    let _ = desk.begin(NOW);
    assert!(matches!(desk.decide(&yes(&open[0]), "Ja, löschen", "de", false), Verdict::Ask { needs_named: false }));
    // the one Iris asked about last is meant
    assert!(matches!(desk.decide(&yes(&open[1]), "Ja, löschen", "de", false), Verdict::Run(_)));
}

#[test]
fn a_yes_that_names_the_one_that_waits_leaves_the_other() {
    let two = [("notification.reply", Risk::Send, json!({"message": "Ja.", "from": "Max"})), ("note.remove", Risk::Delete, json!({"text": "Milch"}))];
    let (desk, open) = desk_with(&two);
    let _ = desk.begin(NOW);
    assert!(matches!(desk.decide(&yes(&open[0]), "Ja, an Max senden", "de", false), Verdict::Run(_)));
    let left = desk.questions(NOW);
    assert_eq!(left.iter().map(|q| (q.id.clone(), q.asked)).collect::<Vec<_>>(), [(open[1].id.clone(), false)]);
}

#[test]
fn a_service_is_not_agreed_to_by_naming_the_action_alone() {
    let (desk, open) = desk_with(&[("reminder.delete", Risk::Delete, json!({"title": "Müll"}))]);
    desk.papers().open[0].question.consent = Some("example.org".into());
    desk.papers().open[0].question.asked = false;
    let _ = desk.begin(NOW);
    assert!(matches!(desk.decide(&yes(&open[0]), "Ja, löschen", "de", false), Verdict::Ask { needs_named: false }));
}

#[test]
fn the_sentence_iris_offered_counts_in_the_language_it_was_offered_in() {
    let (desk, open) = desk_with(&[("reminder.delete", Risk::Delete, json!({"title": "Müll"}))]);
    assert_eq!(open[0].yes_text.as_deref(), Some("Ja, löschen"));
    let _ = desk.begin(NOW);
    assert!(matches!(desk.decide(&yes(&open[0]), "Ja, löschen", "en", false), Verdict::Run(_)));
}
