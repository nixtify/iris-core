//! The open confirmations of the conversation. They outlive the turn that asked: the user may say something else first,
//! agree in a sentence, or tick while Iris is still answering. Whoever carries an action out takes its confirmation off
//! the desk before, in one step, so nothing is ever carried out twice.
//!
//! The desk has a small lock of its own that is never held while the model, the phone or a skill works. A tick is
//! therefore noted at once, also during a turn.

use super::{DraftRef, Executor, Proposed, Session, DRAFT};
use crate::confirm::named::{heard, yes_text, Heard};
use crate::confirm::words::{Decide, Decision, DECIDE};
use crate::confirm::{needs_naming, AboutDraft, Kind, Question, Refused};
use crate::days;
use crate::provider::ToolCall;
use crate::say::SAY;
use crate::select;
use iris_core::actions::Checked;
use iris_core::tool::{self, Risk};
use jiff::civil::Date;
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The action whose words a yes to a draft that deletes something has to have.
const DELETES: &str = "note.delete";

/// The open confirmations, shared by the turns of one conversation.
#[derive(Default)]
pub struct Desk(Mutex<Papers>);

#[derive(Default)]
struct Papers {
    open: Vec<Open>,
    last_id: i64,
}

/// The start of a request: from here on nothing is asked any more. Only [`Desk::begin`] makes one, so no turn starts
/// without it.
#[must_use]
pub struct Begun {
    /// When the user said it, by the host's clock.
    pub(super) at: i64,
}

/// One open confirmation.
pub(super) struct Open {
    question: Question,
    pub checked: Checked,
    kind: Kind,
    /// The language it was asked in: its yes counts in this one too.
    lang: String,
    /// [`Question::asked`] when the running request began: what its answer is judged by.
    was_asked: bool,
    /// It was too old when the running request began.
    lapsed: bool,
    /// The model has been told that it is too old.
    told: bool,
    /// What the model gets to read of it may hold words of others.
    quotes: bool,
    /// Somebody else wrote the character that asked last.
    imported: bool,
    /// The actions whose confirmations it took the place of.
    closed: Vec<String>,
    /// Calls that stood behind it and were never carried out, because the user said something else.
    not_run: Vec<Value>,
    /// `None` while no turn waits for the answer: a draft is asked about after its turn has ended.
    pub paused: Option<Paused>,
}

/// The turn that asked last, as it waits for the answer.
pub(super) struct Paused {
    pub session: Session,
    /// The call that has no result yet: the action itself, or the decision that was no valid yes.
    pub call: ToolCall,
    /// The user has said something since: the calls behind it are not carried out any more.
    pub stale: bool,
}

/// What becomes of the model's decision.
pub(super) enum Verdict {
    /// Agreed: it is off the desk and has to be carried out.
    Run(Box<Open>),
    /// Declined or to be changed: it is off the desk.
    Closed(Box<Open>),
    /// No valid yes: the turn ends with the same question.
    Ask { needs_named: bool },
    Refused(Refused),
}

/// How a draft is asked about.
pub struct Asked<'a> {
    pub lang: &'a str,
    /// The character that speaks is somebody else's: a yes in words has to name what it is to.
    pub imported: bool,
    /// What the question says may hold words of others.
    pub quotes: bool,
    /// Iris's last words are this question.
    pub last: bool,
}

/// An action that is to wait for the user's yes.
pub(super) struct Asking {
    pub checked: Checked,
    pub risk: Risk,
    pub consent: Option<String>,
    /// The question says something the model did not write, such as the real name of a sender.
    pub found: bool,
}

impl Open {
    /// What the model reads about it.
    fn for_model(&self, today: Date) -> Value {
        let q = &self.question;
        let mut out = json!({"id": q.id, "action": q.action, "args": days::named(&Value::Object(q.args.clone()), today), "asked": self.was_asked});
        if let Some(service) = &q.consent {
            out["consent"] = json!(service);
        }
        if q.confirmed {
            out["already_confirmed"] = json!(true);
        } else if self.lapsed {
            out["expired"] = json!(true);
        }
        if !self.closed.is_empty() {
            out["closed"] = json!(self.closed);
        }
        out
    }

    /// Carries out exactly what was checked and shown.
    pub fn execute(&self, executor: &dyn Executor) -> Value {
        if let Some(draft) = self.draft() {
            return executor.drafts().map_or_else(|| json!({"ok": false, "error": "unavailable"}), |drafts| drafts.commit(draft));
        }
        executor.execute_confirmed(&self.question.id, &self.checked, self.question.consent.as_deref())
    }

    pub fn draft(&self) -> Option<&DraftRef> {
        self.question.about_draft.as_ref().map(|about| &about.draft)
    }

    /// What a yes to the draft risks, which the action itself cannot tell. `None` for the question about an action.
    pub fn draft_risk(&self) -> Option<Risk> {
        self.draft().map(|_| self.question.risk)
    }

    /// The result the model reads once it is decided. `result` is what the executor said, or why nothing was done.
    pub fn told(&self, result: &Value) -> Value {
        let mut out = if self.paused.as_ref().is_some_and(|p| p.call.function.name == DECIDE) { self.decided(Some(result)) } else { result.clone() };
        if let (Some(fields), false) = (out.as_object_mut(), self.closed.is_empty()) {
            fields.insert("closed".into(), json!(self.closed));
        }
        out
    }

    /// The result of the decision tool: the action, what came of it, and the calls that are still not carried out.
    pub fn decided(&self, result: Option<&Value>) -> Value {
        let mut out = json!({"ok": result.is_none_or(|r| r["ok"] == true), "action": self.question.action});
        if let Some(result) = result {
            out["result"] = result.clone();
        }
        let not_run = self.left_behind();
        if !not_run.is_empty() {
            out["not_run"] = json!(not_run);
        }
        out
    }

    /// The calls nobody will carry out by themselves any more.
    fn left_behind(&self) -> Vec<Value> {
        let behind = self.paused.as_ref().filter(|p| p.stale).map_or_else(Vec::new, |p| behind(&p.session));
        self.not_run.iter().cloned().chain(behind).collect()
    }

    fn lapsed_at(&self, now: i64) -> bool {
        !self.question.confirmed && self.kind.lapsed(self.question.opened_at, now)
    }

    /// What the user's sentence says about this action, in the language of the request or the one it was asked in.
    fn heard(&self, said: &str, lang: &str) -> Heard {
        // a yes to a draft that deletes has to say so, in the words for deleting a note
        let of = if self.kind == Kind::Draft && self.question.risk == Risk::Delete { DELETES } else { &self.question.action };
        let [a, b] = [lang, self.lang.as_str()].map(|l| heard(of, &self.question.args, said, l));
        Heard { names: a.names || b.names, this_one: a.this_one || b.this_one, doubtful: a.doubtful || b.doubtful, against: a.against || b.against }
    }
}

/// The calls that wait in `session`, as the model can make them again.
pub(super) fn behind(session: &Session) -> Vec<Value> {
    let calls = session.queue.iter().map(|c| &c.function).filter(|f| f.name != SAY).take(session.left).filter(|f| f.name != DECIDE && f.name != select::LOAD);
    calls.map(|f| json!({"tool": f.name, "arguments": serde_json::from_str(&f.arguments).unwrap_or(Value::Null)})).collect()
}

impl Papers {
    fn find(&self, id: &str) -> Result<usize, Refused> {
        self.open.iter().position(|o| o.question.id == id).ok_or(Refused::NotFound)
    }

    /// Takes one off to be carried out. The answer to it will be Iris's last word, so no other question is.
    fn take(&mut self, at: usize) -> Box<Open> {
        let taken = self.open.remove(at);
        self.moves_on();
        Box::new(taken)
    }

    fn moves_on(&mut self) {
        self.open.iter_mut().for_each(|o| o.question.asked = false);
    }

    /// Ids are unlike any earlier one, also after a restart: an old button must not reach a new question.
    fn new_id(&mut self, now: i64) -> String {
        self.last_id = now.max(self.last_id + 1);
        let mut rest = self.last_id;
        let mut digits = Vec::new();
        while rest > 0 {
            digits.push(char::from_digit((rest % 36) as u32, 36).expect("below 36"));
            rest /= 36;
        }
        digits.iter().rev().collect()
    }
}

impl Desk {
    fn papers(&self) -> MutexGuard<'_, Papers> {
        // nothing in here is left half done when a thread panics
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The user said something at `now`: whatever was asked is not Iris's last word any more, and the calls behind a
    /// question are not carried out by themselves. Belongs at the start of every request, also of one the model never
    /// sees.
    pub fn begin(&self, now: i64) -> Begun {
        let mut p = self.papers();
        p.open.retain(|o| !o.told);
        for o in &mut p.open {
            o.was_asked = std::mem::take(&mut o.question.asked);
            o.question.needs_named = false;
            o.lapsed = o.lapsed_at(now);
            if let Some(paused) = &mut o.paused {
                paused.stale = true;
            }
        }
        Begun { at: now }
    }

    /// Whether anything waits for the user at `now`.
    pub fn waits(&self, now: i64) -> bool {
        // a draft waits for as long as the user likes, but only for as long as any other question does it sends every
        // request to the model
        let fresh = |o: &Open| o.kind != Kind::Draft || o.question.asked || !Kind::Action.lapsed(o.question.opened_at, now);
        self.papers().open.iter().any(|o| !o.lapsed_at(now) && fresh(o))
    }

    /// Whether `id` is still here, answered or not.
    pub fn holds(&self, id: &str) -> bool {
        self.papers().find(id).is_ok()
    }

    /// The open confirmations at `now`, oldest first.
    pub fn questions(&self, now: i64) -> Vec<Question> {
        self.papers().open.iter().filter(|o| !o.lapsed && !o.lapsed_at(now)).map(|o| o.question.clone()).collect()
    }

    /// The user ticked `id` at `now`. It counts from here on, whenever it is carried out ([`crate::Agent::carry_out`]).
    pub fn tick(&self, id: &str, now: i64) -> Result<(), Refused> {
        let mut p = self.papers();
        let at = p.find(id)?;
        if p.open[at].question.confirmed {
            // the first tick carries it out
            return Err(Refused::NotFound);
        }
        if p.open[at].lapsed || p.open[at].lapsed_at(now) {
            p.open.remove(at);
            return Err(Refused::Expired);
        }
        p.open[at].question.confirmed = true;
        Ok(())
    }

    /// The user stopped before the tick was carried out: the question is open again.
    pub(super) fn untick(&self, id: &str) -> Result<(), Refused> {
        let mut p = self.papers();
        let at = p.find(id)?;
        p.open[at].question.confirmed = false;
        Ok(())
    }

    /// The user dismissed `id`: it is closed at once, unless it was ticked before.
    pub fn close(&self, id: &str) -> Result<Closed, Refused> {
        let mut p = self.papers();
        let at = p.find(id)?;
        if p.open[at].question.confirmed {
            return Err(Refused::AlreadyConfirmed);
        }
        Ok(Closed(Box::new(p.open.remove(at))))
    }

    /// Iris goes on with something else: no question is her last word any more.
    pub(super) fn moves_on(&self) {
        self.papers().moves_on();
    }

    pub(super) fn take_ticked(&self, id: &str) -> Result<Box<Open>, Refused> {
        let mut p = self.papers();
        let at = p.find(id)?;
        if !p.open[at].question.confirmed {
            return Err(Refused::NotFound);
        }
        Ok(p.take(at))
    }

    /// What the model reads about the open confirmations at the start of a turn, and whether that may hold words of
    /// others.
    pub(super) fn for_model(&self, today: Date) -> (Vec<Value>, bool) {
        let mut p = self.papers();
        p.open.iter_mut().for_each(|o| o.told = o.lapsed);
        (p.open.iter().map(|o| o.for_model(today)).collect(), p.open.iter().any(|o| o.quotes))
    }

    /// `session` ends with a new question. There is one single action at a time: an earlier one is closed and not
    /// carried out, except when the user has ticked it.
    pub(super) fn open(&self, asking: Asking, session: Session, call: ToolCall, now: i64) -> Question {
        let mut p = self.papers();
        let (kept, closed): (Vec<Open>, Vec<Open>) = std::mem::take(&mut p.open).into_iter().partition(|o| o.question.confirmed || o.kind != Kind::Action);
        p.open = kept;
        let Asking { checked, risk, consent, found } = asking;
        let args = checked.shown();
        let question = Question {
            id: p.new_id(now),
            yes_text: (session.imported || needs_naming(risk)).then(|| yes_text(&checked.id, &args, &session.lang)).flatten(),
            action: checked.id.clone(),
            args,
            risk,
            asked: true,
            opened_at: now,
            confirmed: false,
            needs_named: false,
            consent,
            about_draft: None,
        };
        p.open.push(Open {
            question: question.clone(),
            kind: Kind::Action,
            lang: session.lang.clone(),
            was_asked: false,
            lapsed: false,
            told: false,
            quotes: session.results || found,
            imported: session.imported,
            closed: closed.into_iter().filter(|o| !o.lapsed).map(|o| o.question.action).collect(),
            not_run: Vec::new(),
            checked,
            paused: Some(Paused { session, call, stale: false }),
        });
        question
    }

    /// Asks about a finished draft, in the place of a question about an earlier state of it.
    pub fn propose(&self, proposed: Proposed, how: Asked, now: i64) -> Question {
        let Proposed { draft, facts, spoken, yes } = proposed;
        let mut p = self.papers();
        p.open.retain(|o| o.kind != Kind::Draft);
        if how.last {
            p.moves_on();
        }
        let risk = if yes.is_some() { Risk::Delete } else { Risk::Act };
        let question = Question {
            id: p.new_id(now),
            yes_text: yes.or_else(|| how.imported.then(|| yes_text(DRAFT, &facts, how.lang)).flatten()),
            action: DRAFT.into(),
            args: facts.clone(),
            risk,
            asked: how.last,
            opened_at: now,
            confirmed: false,
            needs_named: false,
            consent: None,
            about_draft: Some(Box::new(AboutDraft { draft, spoken })),
        };
        p.open.push(Open {
            question: question.clone(),
            kind: Kind::Draft,
            lang: how.lang.to_string(),
            was_asked: false,
            lapsed: false,
            told: false,
            quotes: how.quotes,
            imported: how.imported,
            closed: Vec::new(),
            not_run: Vec::new(),
            checked: Checked { id: DRAFT.into(), args: facts, target: None },
            paused: None,
        });
        question
    }

    /// Drops a question about any other draft than the one that `waiting` names, the only one there is. Whether there is a
    /// question about that one.
    pub fn asks_about(&self, waiting: Option<&DraftRef>) -> bool {
        let mut p = self.papers();
        p.open.retain(|o| o.kind != Kind::Draft || o.draft() == waiting);
        p.open.iter().any(|o| o.kind == Kind::Draft)
    }

    /// What the model's decision comes to. `said` is the user's own sentence, in `lang`. `imported`: a character somebody
    /// else wrote decides. It may want a yes to everything, so only the user's own words that name the action are one.
    pub(super) fn decide(&self, decide: &Decide, said: &str, lang: &str, imported: bool) -> Verdict {
        let mut p = self.papers();
        let at = match p.find(&decide.id) {
            Ok(at) => at,
            Err(refused) => return Verdict::Refused(refused),
        };
        let open = &p.open[at];
        if open.question.confirmed {
            return Verdict::Refused(Refused::AlreadyConfirmed);
        }
        if decide.decision != Decision::Yes {
            return Verdict::Closed(Box::new(p.open.remove(at)));
        }
        if open.lapsed {
            p.open.remove(at);
            return Verdict::Refused(Refused::Expired);
        }
        let claimed = decide.named.as_deref().is_some_and(|n| tool::name_of(n) == tool::name_of(&open.question.action));
        let heard = open.heard(said, lang);
        let named = claimed && heard.names;
        // a yes to something Iris did not ask last counts only when it can mean nothing else
        let only_this = || p.open.iter().filter(|o| !o.lapsed && o.heard(said, lang).this_one).count() == 1;
        let meant = open.was_asked || (claimed && heard.this_one && open.question.consent.is_none() && only_this());
        // also when the user has gone on to another character since
        let must_name = imported || open.imported || needs_naming(open.question.risk);
        // the model may take a no for a yes: where that cannot be taken back, the sentence must not hold one
        let final_step = must_name || open.question.consent.is_some();
        if meant && (named || !must_name) && !heard.doubtful && !(final_step && heard.against) {
            return Verdict::Run(p.take(at));
        }
        Verdict::Ask { needs_named: must_name && !named }
    }

    /// `session` ends with the question `id` once more. What the user is asked and since when stays. Gives the session
    /// back when the question is gone or ticked by now.
    pub(super) fn ask_again(&self, id: &str, needs_named: bool, session: Session, call: ToolCall) -> Result<Question, (Box<Session>, ToolCall, Refused)> {
        let mut p = self.papers();
        let at = match p.find(id) {
            Ok(at) if p.open[at].question.confirmed => return Err((Box::new(session), call, Refused::AlreadyConfirmed)),
            Ok(at) => at,
            Err(refused) => return Err((Box::new(session), call, refused)),
        };
        let open = &mut p.open[at];
        open.not_run = open.left_behind();
        open.quotes |= session.results;
        open.imported = session.imported;
        open.lang.clone_from(&session.lang);
        open.question.asked = true;
        open.question.needs_named = needs_named;
        // what a draft deletes is already in the words for it
        let words_of_its_own = open.kind == Kind::Draft && open.question.risk == Risk::Delete;
        if !words_of_its_own && (needs_named || open.question.yes_text.is_some()) {
            open.question.yes_text = yes_text(&open.question.action, &open.question.args, &open.lang);
        }
        open.paused = Some(Paused { session, call, stale: false });
        Ok(open.question.clone())
    }
}

/// A confirmation the user dismissed. Dropping it is all there is to do; [`crate::Agent::decline`] lets the model answer.
pub struct Closed(pub(super) Box<Open>);

impl Closed {
    /// The draft it was about. That is still there: whoever drops the question without [`crate::Agent::decline`] rejects it.
    pub fn draft(&self) -> Option<&DraftRef> {
        self.0.draft()
    }
}

#[cfg(test)]
mod tests;
