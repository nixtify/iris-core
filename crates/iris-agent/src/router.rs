//! Who answers a request: the local brain or the language model, and with which model tier.
//!
//! The user picks a [`Mode`]; the router judges the request's [`Difficulty`] (by difficulty, not by topic) and picks
//! the route and the tier. A request is easy when it is one action, short, the local network is very sure of it and
//! it needs no data combined. The words that show several requests or combined data are language data in
//! `core/lang/router/<code>.toml`.

use crate::tier::{ModelRef, Tier};
use crate::Error;
use iris_core::Prediction;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

const DE: &str = include_str!("../../../lang/router/de.toml");
const EN: &str = include_str!("../../../lang/router/en.toml");

/// Most words of an easy request ("Zeige mir, wo ich als Nächstes hin muss" has eight).
pub const EASY_WORDS: usize = 8;
/// How sure the local network must be of an easy request.
pub const EASY_P: f32 = 0.95;
/// Most words of a request of normal difficulty.
pub const NORMAL_WORDS: usize = 14;
/// How sure the local network must be to handle a request itself in [`Mode::Balanced`].
pub const NORMAL_P: f32 = 0.75;

/// How much the language model is used, chosen by the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Only the local brain; nothing goes online.
    Local,
    /// The local brain first; the model when the brain is unsure or the request is more than one plain command.
    Balanced,
    /// The model first; the local brain only when the phone is offline or the model failed.
    AiFirst,
    /// The model, except the easiest single commands, which the local brain does at once.
    MostlyAi,
    /// Always the model; the local brain only when the phone is offline, and the user is told.
    OnlyAi,
}

/// The user's choice of model tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TierChoice {
    /// By the request's difficulty: easy Blitz, normal Standard, hard Max.
    Auto,
    Fixed(Tier),
}

/// The models the user chose, one per tier.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Models {
    #[serde(default)]
    pub blitz: Option<ModelRef>,
    #[serde(default)]
    pub standard: Option<ModelRef>,
    #[serde(default)]
    pub max: Option<ModelRef>,
    #[serde(default)]
    pub private: Option<ModelRef>,
}

impl Models {
    pub fn get(&self, tier: Tier) -> Option<&ModelRef> {
        match tier {
            Tier::Blitz => self.blitz.as_ref(),
            Tier::Standard => self.standard.as_ref(),
            Tier::Max => self.max.as_ref(),
            Tier::Private => self.private.as_ref(),
        }
    }
}

/// The user's settings for the router.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub mode: Mode,
    pub tier: TierChoice,
    /// Only models whose provider keeps no prompts.
    #[serde(default)]
    pub private_only: bool,
    #[serde(default)]
    pub models: Models,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// One action, short, the local network is very sure of it, no data to combine.
    Easy,
    /// One request the local network understood, nothing to combine.
    Normal,
    /// Several requests, data to combine, a question about earlier turns, or something the network did not understand.
    Hard,
}

/// What the router knows about a request.
pub struct Signals<'a> {
    pub text: &'a str,
    pub lang: &'a str,
    /// The local network's most likely reading.
    pub top: Option<&'a Prediction>,
    /// The core asked a question and this is the answer: it stays with the local dialogue.
    pub open_question: bool,
    /// An action of the model waits for the user's yes: only the model can say whether this answers it.
    pub open_confirmation: bool,
    /// The sentence asks for the local brain's last answer or request once more, and it still has it
    /// (`Engine::can_repeat`).
    pub repeat: bool,
    /// The phone is online.
    pub online: bool,
}

/// Where a request goes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Route {
    Local {
        /// Local only because the model cannot be reached; the user is told.
        offline: bool,
    },
    Agent {
        tier: Tier,
        model: ModelRef,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Decision {
    pub route: Route,
    pub difficulty: Difficulty,
    /// Why, as a stable code for the log: `mode_local`, `open_question`, `open_confirmation`, `repeat`, `easy`, `understood`,
    /// `hard`, `ai`, `offline`, `no_model`, `no_private_model`.
    pub reason: &'static str,
}

/// What happens when the model failed on a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fallback {
    /// The local brain answers instead.
    Local,
    /// The local brain answers, and the user is told that the model could not be reached.
    LocalWithNotice,
    /// The user is told what went wrong; nothing else answers.
    Error,
}

struct Words {
    reference: Regex,
    multi: Vec<Regex>,
    combine: Vec<Regex>,
}

#[derive(Deserialize)]
struct RawWords {
    reference: String,
    multi: Vec<String>,
    combine: Vec<String>,
}

fn compile(source: &str) -> Words {
    let raw: RawWords = toml::from_str(source).expect("router words are valid");
    let re = |s: &str| Regex::new(s).expect("router pattern is valid");
    Words { reference: re(&raw.reference), multi: raw.multi.iter().map(|s| re(s)).collect(), combine: raw.combine.iter().map(|s| re(s)).collect() }
}

fn words(lang: &str) -> &'static Words {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", compile(DE)), ("en", compile(EN))]));
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// Labels of the network that are no request the local skills carry out: not understood, chat, and answers to a
/// question of the dialogue.
fn local_action(label: &str) -> bool {
    label != "none" && !label.starts_with("smalltalk") && !label.starts_with("op_")
}

/// How hard the request is, judged by its form and the network's certainty, not by its topic.
pub fn difficulty(s: &Signals) -> Difficulty {
    let w = words(s.lang);
    let count = s.text.split_whitespace().count();
    let several = w.multi.iter().any(|r| r.is_match(s.text));
    let combine = w.combine.iter().any(|r| r.is_match(s.text));
    let reference = w.reference.is_match(s.text);
    let (label, p) = s.top.map_or(("none", 0.0), |t| (t.label.as_str(), t.p));
    if several || combine || reference || !local_action(label) {
        return Difficulty::Hard;
    }
    if count <= EASY_WORDS && p >= EASY_P {
        Difficulty::Easy
    } else if count <= NORMAL_WORDS && p >= NORMAL_P {
        Difficulty::Normal
    } else {
        Difficulty::Hard
    }
}

/// The tier for a request of `difficulty`.
pub fn tier_for(difficulty: Difficulty, choice: TierChoice, private_only: bool) -> Tier {
    match choice {
        TierChoice::Fixed(t) => t,
        TierChoice::Auto if private_only => Tier::Private,
        TierChoice::Auto => match difficulty {
            Difficulty::Easy => Tier::Blitz,
            Difficulty::Normal => Tier::Standard,
            Difficulty::Hard => Tier::Max,
        },
    }
}

/// The model for `tier`, or the nearest tier the user filled in. With `private_only` only private models count.
pub fn pick(models: &Models, tier: Tier, private_only: bool) -> Option<(Tier, &ModelRef)> {
    let order: &[Tier] = match tier {
        Tier::Blitz => &[Tier::Blitz, Tier::Standard, Tier::Max, Tier::Private],
        Tier::Standard => &[Tier::Standard, Tier::Max, Tier::Blitz, Tier::Private],
        Tier::Max => &[Tier::Max, Tier::Standard, Tier::Blitz, Tier::Private],
        Tier::Private => &[Tier::Private, Tier::Standard, Tier::Max, Tier::Blitz],
    };
    order.iter().find_map(|t| models.get(*t).filter(|m| !private_only || m.private).map(|m| (*t, m)))
}

/// Where the request goes.
pub fn route(settings: &Settings, s: &Signals) -> Decision {
    let difficulty = difficulty(s);
    let local = |reason, offline| Decision { route: Route::Local { offline }, difficulty, reason };
    if settings.mode == Mode::Local {
        return local("mode_local", false);
    }
    if s.open_question {
        return local("open_question", false);
    }
    let reason = match settings.mode {
        Mode::Local => unreachable!(),
        _ if s.open_confirmation => "open_confirmation",
        // the model knows a private answer of the phone only as a placeholder
        Mode::Balanced if s.repeat => return local("repeat", false),
        Mode::Balanced if difficulty != Difficulty::Hard => return local("understood", false),
        Mode::MostlyAi if difficulty == Difficulty::Easy => return local("easy", false),
        Mode::Balanced => "hard",
        _ => "ai",
    };
    if !s.online {
        // in Balanced and AI first the local brain simply takes over; in the AI modes the user is told
        return local("offline", matches!(settings.mode, Mode::MostlyAi | Mode::OnlyAi));
    }
    let wanted = tier_for(difficulty, settings.tier, settings.private_only);
    match pick(&settings.models, wanted, settings.private_only) {
        Some((tier, model)) => Decision { route: Route::Agent { tier, model: model.clone() }, difficulty, reason },
        None => local(if settings.private_only { "no_private_model" } else { "no_model" }, false),
    }
}

/// What happens after the model failed with `error` in `mode`.
pub fn on_failure(mode: Mode, error: Error) -> Fallback {
    let unreachable = matches!(error, Error::Network);
    match mode {
        Mode::Local | Mode::Balanced | Mode::AiFirst => Fallback::Local,
        Mode::MostlyAi | Mode::OnlyAi if unreachable => Fallback::LocalWithNotice,
        Mode::MostlyAi | Mode::OnlyAi => Fallback::Error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Provider;

    fn model(name: &str, private: bool) -> ModelRef {
        ModelRef { provider: if private { Provider::Venice } else { Provider::OpenRouter }, model: name.into(), private }
    }

    fn settings(mode: Mode) -> Settings {
        Settings {
            mode,
            tier: TierChoice::Auto,
            private_only: false,
            models: Models { blitz: Some(model("fast", false)), standard: Some(model("std", false)), max: Some(model("big", false)), private: Some(model("priv", true)) },
        }
    }

    fn top(label: &str, p: f32) -> Prediction {
        Prediction { label: label.into(), p }
    }

    fn signals<'a>(text: &'a str, top: &'a Prediction) -> Signals<'a> {
        Signals { text, lang: "de", top: Some(top), open_question: false, open_confirmation: false, repeat: false, online: true }
    }

    // The predictions below are what the shipped network (models/brain) gives for these sentences.

    #[test]
    fn where_to_go_next_is_easy_the_week_with_homework_is_hard() {
        let next = top("school_room", 1.0);
        assert_eq!(difficulty(&signals("Zeige mir, wo ich als Nächstes hin muss", &next)), Difficulty::Easy);
        let week = top("school_timetable", 0.74);
        assert_eq!(difficulty(&signals("Zeig mir den Stundenplan für die Woche und ob ich Hausaufgaben habe", &week)), Difficulty::Hard);
        // the same topic in one plain question is not hard
        let homework = top("school_homework", 1.0);
        assert_eq!(difficulty(&signals("Welche Hausaufgaben habe ich auf", &homework)), Difficulty::Easy);
    }

    #[test]
    fn two_requests_in_one_sentence_are_hard_even_when_the_network_is_sure() {
        // the network reads only the timer (timer_set 1.00)
        let t = top("timer_set", 1.0);
        assert_eq!(difficulty(&signals("Mach das Licht an und stell einen Timer auf fünf Minuten", &t)), Difficulty::Hard);
        let e = Prediction { label: "timer_set".into(), p: 1.0 };
        let en = Signals { text: "Turn on the light and set a timer for five minutes", lang: "en", top: Some(&e), open_question: false, open_confirmation: false, repeat: false, online: true };
        assert_eq!(difficulty(&en), Difficulty::Hard);
        // "Milch und Eier" is one request with two entries
        let l = top("list_add", 1.0);
        assert_eq!(difficulty(&signals("Setz Milch und Eier auf die Einkaufsliste", &l)), Difficulty::Easy);
        let next = top("music_next", 1.0);
        let en_next = Signals { text: "next song", lang: "en", top: Some(&next), open_question: false, open_confirmation: false, repeat: false, online: true };
        assert_eq!(difficulty(&en_next), Difficulty::Easy);
    }

    #[test]
    fn an_unsure_or_unknown_reading_is_not_easy() {
        // the network reads a message to someone as a note, and is not sure (note_add 0.84)
        let n = top("note_add", 0.84);
        assert_eq!(difficulty(&signals("Schreib Alex, dass ich später komme", &n)), Difficulty::Normal);
        let none = top("none", 1.0);
        assert_eq!(difficulty(&signals("Wer hat die Relativitätstheorie erfunden", &none)), Difficulty::Hard);
        let hi = top("smalltalk_greeting", 1.0);
        assert_eq!(difficulty(&signals("Hallo", &hi)), Difficulty::Hard);
        let why = top("reminder_create", 0.9);
        assert_eq!(difficulty(&signals("Warum hast du mich um fünf erinnert", &why)), Difficulty::Hard);
        let long = top("list_add", 0.99);
        assert_eq!(difficulty(&signals("Kannst du bitte auf die Einkaufsliste für das Wochenende noch Milch Eier Brot Butter Käse und Äpfel setzen", &long)), Difficulty::Hard);
    }

    #[test]
    fn local_mode_never_goes_online() {
        let s = settings(Mode::Local);
        let none = top("none", 1.0);
        assert_eq!(route(&s, &signals("Wer hat die Relativitätstheorie erfunden", &none)).route, Route::Local { offline: false });
    }

    #[test]
    fn balanced_stays_local_for_what_it_understood() {
        let s = settings(Mode::Balanced);
        let t = top("timer_set", 1.0);
        assert_eq!(route(&s, &signals("Stell einen Timer auf 10 Minuten", &t)).route, Route::Local { offline: false });
        let n = top("note_add", 0.84);
        assert_eq!(route(&s, &signals("Schreib Alex, dass ich später komme", &n)).route, Route::Local { offline: false });
        let week = top("school_timetable", 0.74);
        let d = route(&s, &signals("Zeig mir den Stundenplan für die Woche und ob ich Hausaufgaben habe", &week));
        assert_eq!(d.route, Route::Agent { tier: Tier::Max, model: model("big", false) });
    }

    #[test]
    fn ai_first_sends_everything_to_the_model() {
        let s = settings(Mode::AiFirst);
        // the shopping sentence that once became an odd reminder goes to the model, which puts it on the list
        let l = top("list_add", 1.0);
        let d = route(&s, &signals("Wir brauchen für morgen noch Milch, Eier und Brot", &l));
        assert!(matches!(d.route, Route::Agent { .. }), "{d:?}");
        let f = top("flashlight_on", 1.0);
        assert!(matches!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Agent { tier: Tier::Blitz, .. }));
    }

    #[test]
    fn almost_only_ai_keeps_only_the_easiest_commands_local() {
        let s = settings(Mode::MostlyAi);
        let next = top("school_room", 1.0);
        assert_eq!(route(&s, &signals("Zeige mir, wo ich als Nächstes hin muss", &next)).reason, "easy");
        let f = top("flashlight_on", 1.0);
        assert_eq!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Local { offline: false });
        let week = top("school_timetable", 0.74);
        assert!(matches!(route(&s, &signals("Zeig mir den Stundenplan für die Woche und ob ich Hausaufgaben habe", &week)).route, Route::Agent { tier: Tier::Max, .. }));
        let n = top("note_add", 0.84);
        assert!(matches!(route(&s, &signals("Schreib Alex, dass ich später komme", &n)).route, Route::Agent { tier: Tier::Standard, .. }));
    }

    #[test]
    fn only_ai_answers_everything_with_the_model_and_offline_says_so() {
        let s = settings(Mode::OnlyAi);
        let f = top("flashlight_on", 1.0);
        assert!(matches!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Agent { .. }));
        let mut off = signals("Taschenlampe an", &f);
        off.online = false;
        assert_eq!(route(&s, &off).route, Route::Local { offline: true });
        assert_eq!(route(&settings(Mode::AiFirst), &off).route, Route::Local { offline: false });
    }

    #[test]
    fn an_answer_to_the_cores_question_stays_local() {
        let a = top("op_answer", 1.0);
        let mut sig = signals("um fünf", &a);
        sig.open_question = true;
        assert_eq!(route(&settings(Mode::OnlyAi), &sig).reason, "open_question");
    }

    #[test]
    fn while_an_action_waits_for_a_yes_every_sentence_goes_to_the_model_that_can_tell() {
        let f = top("flashlight_on", 1.0);
        let mut sig = signals("Taschenlampe an", &f);
        sig.open_confirmation = true;
        for mode in [Mode::Balanced, Mode::MostlyAi, Mode::AiFirst, Mode::OnlyAi] {
            let d = route(&settings(mode), &sig);
            assert!(matches!(d.route, Route::Agent { .. }) && d.reason == "open_confirmation", "{mode:?}: {d:?}");
        }
        assert_eq!(route(&settings(Mode::Local), &sig).reason, "mode_local");
        sig.online = false;
        assert_eq!(route(&settings(Mode::Balanced), &sig).reason, "offline");
        // the core's own question was asked by the phone, and the phone waits for its answer
        sig.open_question = true;
        assert_eq!(route(&settings(Mode::OnlyAi), &sig).reason, "open_question");
    }

    #[test]
    fn balanced_leaves_a_repetition_to_the_phone_that_can_give_it() {
        // what the shipped network gives for the sentence; every op_ label is hard
        let again = top("op_say_again", 1.0);
        let mut sig = signals("Sag das nochmal", &again);
        let model = |s: &Signals, mode| matches!(route(&settings(mode), s).route, Route::Agent { .. });
        assert!(model(&sig, Mode::Balanced));
        sig.repeat = true;
        for online in [true, false] {
            sig.online = online;
            let d = route(&settings(Mode::Balanced), &sig);
            assert_eq!((d.route, d.reason), (Route::Local { offline: false }, "repeat"), "online: {online}");
        }
        sig.online = true;
        for mode in [Mode::AiFirst, Mode::MostlyAi, Mode::OnlyAi] {
            assert!(model(&sig, mode), "{mode:?}");
        }
        assert_eq!(route(&settings(Mode::Local), &sig).reason, "mode_local");
        // with an action that waits for a yes, the model still sees every sentence
        sig.open_confirmation = true;
        assert_eq!(route(&settings(Mode::Balanced), &sig).reason, "open_confirmation");
    }

    #[test]
    fn privacy_allows_only_private_models() {
        let mut s = settings(Mode::OnlyAi);
        s.private_only = true;
        let f = top("flashlight_on", 1.0);
        assert_eq!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Agent { tier: Tier::Private, model: model("priv", true) });
        // a fixed tier whose model is not private falls back to a private one
        s.tier = TierChoice::Fixed(Tier::Max);
        assert_eq!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Agent { tier: Tier::Private, model: model("priv", true) });
        s.models.private = None;
        let d = route(&s, &signals("Taschenlampe an", &f));
        assert_eq!((d.route, d.reason), (Route::Local { offline: false }, "no_private_model"));
    }

    #[test]
    fn a_missing_tier_takes_the_nearest_one() {
        let mut s = settings(Mode::OnlyAi);
        s.models.blitz = None;
        let f = top("flashlight_on", 1.0);
        assert!(matches!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Agent { tier: Tier::Standard, .. }));
        s.models = Models::default();
        assert_eq!(route(&s, &signals("Taschenlampe an", &f)).reason, "no_model");
    }

    #[test]
    fn after_a_failure_only_the_ai_modes_refuse_the_local_brain() {
        assert_eq!(on_failure(Mode::AiFirst, Error::Credits), Fallback::Local);
        assert_eq!(on_failure(Mode::Balanced, Error::Network), Fallback::Local);
        assert_eq!(on_failure(Mode::OnlyAi, Error::Network), Fallback::LocalWithNotice);
        assert_eq!(on_failure(Mode::MostlyAi, Error::Credits), Fallback::Error);
    }

    #[test]
    fn every_language_has_router_words() {
        for lang in ["de", "en"] {
            let w = words(lang);
            assert!(!w.multi.is_empty() && !w.combine.is_empty());
        }
    }
}
