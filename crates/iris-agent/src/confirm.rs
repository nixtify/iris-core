//! A question that waits for the user's yes: what the app shows of it, what kind of yes it needs and how long it counts.
//! Which sentence is such a yes is judged by the model and checked in [`named`]; the open questions themselves are kept
//! by [`crate::Desk`].

use crate::DraftRef;
use iris_core::tool::Risk;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::OnceLock;

pub(crate) mod named;
pub(crate) mod words;

/// An open confirmation as the app shows it: the checked arguments, never words of the model.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Question {
    /// Names this confirmation, in `agent_confirm` as well as for the model. A new question has a new one.
    pub id: String,
    /// The action's id, such as `notification.reply`.
    pub action: String,
    /// What it is really about ([`iris_core::actions::Checked::shown`]), whatever the model called it.
    pub args: Map<String, Value>,
    pub risk: Risk,
    /// Iris's last words were this question: a plain yes means it.
    pub asked: bool,
    /// When it was asked first, by the host's clock.
    pub opened_at: i64,
    /// The user has ticked it, and it is carried out as soon as the running turn ends.
    #[serde(skip_serializing_if = "is_false")]
    pub confirmed: bool,
    /// The user agreed, but not in words that name the action.
    #[serde(skip_serializing_if = "is_false")]
    pub needs_named: bool,
    /// A sentence that agrees; there whenever the yes must name the action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yes_text: Option<String>,
    /// The yes also lets this online service be used from now on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent: Option<String>,
    /// It is about a draft, and `args` has what the draft comes to.
    #[serde(flatten)]
    pub about_draft: Option<Box<AboutDraft>>,
}

/// What a question about a draft has beside the fields of any other.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AboutDraft {
    /// Names the draft for whoever shows all of it.
    pub draft: DraftRef,
    /// What it comes to as a sentence, for a user who only listens.
    pub spoken: String,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// Why an answer to a confirmation does nothing. The codes are stable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// No open confirmation has this id: it was carried out, closed or never there.
    #[error("not_found")]
    NotFound,
    /// Too old, or the host's clock went back.
    #[error("expired")]
    Expired,
    /// The user has ticked it already.
    #[error("already_confirmed")]
    AlreadyConfirmed,
}

/// What waits. How long a question counts belongs to its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// One action of the model that takes effect at once.
    Action,
    /// A draft. It waits for as long as the user likes, also over a restart: whether it still fits is checked at the yes.
    Draft,
}

impl Kind {
    /// Whether a yes at `now` comes too late for a question of `opened_at`. A clock that went back says nothing about
    /// how much time has passed, so that is too late as well.
    pub fn lapsed(self, opened_at: i64, now: i64) -> bool {
        self == Kind::Action && !(0..rules().action.lapses_after_minutes * 60_000).contains(&(now - opened_at))
    }
}

/// Whether a spoken yes to an action of this risk must name it.
pub(crate) fn needs_naming(risk: Risk) -> bool {
    let yes = &rules().yes;
    let needed = match risk {
        Risk::Read => yes.read,
        Risk::Act => yes.act,
        Risk::Send => yes.send,
        Risk::Delete => yes.delete,
        Risk::Pay => yes.pay,
    };
    needed == Yes::Named
}

/// `data/confirm.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    yes: PerRisk,
    action: Action,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PerRisk {
    read: Yes,
    act: Yes,
    send: Yes,
    delete: Yes,
    pay: Yes,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Yes {
    Clear,
    Named,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    lapses_after_minutes: i64,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| toml::from_str(include_str!("../data/confirm.toml")).expect("data/confirm.toml is valid"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_reaches_others_deletes_or_costs_money_needs_a_yes_that_names_it() {
        let named: Vec<Risk> = [Risk::Read, Risk::Act, Risk::Send, Risk::Delete, Risk::Pay].into_iter().filter(|r| needs_naming(*r)).collect();
        assert_eq!(named, [Risk::Send, Risk::Delete, Risk::Pay]);
    }

    #[test]
    fn a_question_counts_for_ten_minutes_and_not_when_the_clock_went_back() {
        const MINUTE: i64 = 60_000;
        let lapsed = |after: i64| Kind::Action.lapsed(5 * MINUTE, 5 * MINUTE + after);
        assert!(!lapsed(0) && !lapsed(10 * MINUTE - 1));
        assert!(lapsed(10 * MINUTE) && lapsed(-1));
        assert!(!Kind::Draft.lapsed(5 * MINUTE, 50_000 * MINUTE) && !Kind::Draft.lapsed(5 * MINUTE, 0), "a draft waits");
    }
}
