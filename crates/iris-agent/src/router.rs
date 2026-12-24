//! Who answers a request: the local brain or the language model, and how much the model thinks about it.
//!
//! The user picks a [`Mode`]; the router judges the request's [`Difficulty`] (by difficulty, not by topic) and picks
//! the route and the model's [`Level`]. A request is easy when it is one action, short, the local network is very sure of it and
//! it needs no data combined. The words that show several requests or combined data are language data in
//! `core/lang/router/<code>.toml`.

use crate::model::{level, Level, ModelRef, Thinking};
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

/// The user's settings for the router. A field it does not know is refused: a host that still sends the settings of an
/// earlier version would otherwise believe that they count.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub mode: Mode,
    /// `None`: the user has not chosen one yet.
    #[serde(default)]
    pub model: Option<ModelRef>,
    pub thinking: Thinking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// Small talk or a short answer ("ja"): the phone has no skill for it, but there is nothing to think about either.
    Talk,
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
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Local {
        /// Local only because the model cannot be reached; the user is told.
        offline: bool,
    },
    Agent {
        model: ModelRef,
        level: Level,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub route: Route,
    pub difficulty: Difficulty,
    /// Why, as a stable code for the log: `mode_local`, `open_question`, `open_confirmation`, `repeat`, `easy`, `understood`,
    /// `talk`, `hard`, `ai`, `offline`, `no_model`.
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
    short: Regex,
    multi: Vec<Regex>,
    combine: Vec<Regex>,
}

#[derive(Deserialize)]
struct RawWords {
    reference: String,
    short: String,
    multi: Vec<String>,
    combine: Vec<String>,
}

fn compile(source: &str) -> Words {
    let raw: RawWords = toml::from_str(source).expect("router words are valid");
    let re = |s: &str| Regex::new(s).expect("router pattern is valid");
    Words { reference: re(&raw.reference), short: re(&raw.short), multi: raw.multi.iter().map(|s| re(s)).collect(), combine: raw.combine.iter().map(|s| re(s)).collect() }
}

fn words(lang: &str) -> &'static Words {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", compile(DE)), ("en", compile(EN))]));
    all.get(lang).unwrap_or_else(|| &all["en"])
}

/// Labels of the network for chat and for answers to a question of the dialogue: no request the local skills carry out.
fn talk(label: &str) -> bool {
    label.starts_with("smalltalk") || label.starts_with("op_")
}

/// How hard the request is, judged by its form and the network's certainty, not by its topic.
pub fn difficulty(s: &Signals) -> Difficulty {
    let w = words(s.lang);
    let count = s.text.split_whitespace().count();
    let several = w.multi.iter().any(|r| r.is_match(s.text));
    let combine = w.combine.iter().any(|r| r.is_match(s.text));
    let reference = w.reference.is_match(s.text);
    let (label, p) = s.top.map_or(("none", 0.0), |t| (t.label.as_str(), t.p));
    if several || combine || reference {
        return Difficulty::Hard;
    }
    // the network reads a sentence without what was said before, so it does not understand a lone "ja"
    if count <= EASY_WORDS && w.short.is_match(s.text) {
        return Difficulty::Talk;
    }
    if label == "none" {
        return Difficulty::Hard;
    }
    if talk(label) {
        return if count <= NORMAL_WORDS && p >= NORMAL_P { Difficulty::Talk } else { Difficulty::Hard };
    }
    if count <= EASY_WORDS && p >= EASY_P {
        Difficulty::Easy
    } else if count <= NORMAL_WORDS && p >= NORMAL_P {
        Difficulty::Normal
    } else {
        Difficulty::Hard
    }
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
        Mode::Balanced if matches!(difficulty, Difficulty::Easy | Difficulty::Normal) => return local("understood", false),
        Mode::MostlyAi if difficulty == Difficulty::Easy => return local("easy", false),
        Mode::Balanced if difficulty == Difficulty::Talk => "talk",
        Mode::Balanced => "hard",
        _ => "ai",
    };
    if !s.online {
        // in Balanced and AI first the local brain simply takes over; in the AI modes the user is told
        return local("offline", matches!(settings.mode, Mode::MostlyAi | Mode::OnlyAi));
    }
    match &settings.model {
        Some(model) => Decision { route: Route::Agent { model: model.clone(), level: level(model, &settings.thinking, difficulty) }, difficulty, reason },
        None => local("no_model", false),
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

    fn settings(mode: Mode) -> Settings {
        let model = ModelRef { provider: Provider::Venice, model: "m".into(), thinks: true, levels: vec!["low".into(), "high".into()] };
        Settings { mode, model: Some(model), thinking: Thinking::Auto }
    }

    /// The level the model gets the request with; `None` when it stays local.
    fn sent(d: &Decision) -> Option<&str> {
        match &d.route {
            Route::Agent { level, .. } => level.name.as_deref(),
            Route::Local { .. } => None,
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
        assert_eq!(difficulty(&signals("Hallo", &hi)), Difficulty::Talk);
        let why = top("reminder_create", 0.9);
        assert_eq!(difficulty(&signals("Warum hast du mich um fünf erinnert", &why)), Difficulty::Hard);
        let long = top("list_add", 0.99);
        assert_eq!(difficulty(&signals("Kannst du bitte auf die Einkaufsliste für das Wochenende noch Milch Eier Brot Butter Käse und Äpfel setzen", &long)), Difficulty::Hard);
    }

    #[test]
    fn small_talk_and_a_short_answer_are_nothing_to_think_about() {
        let none = top("none", 1.0);
        for yes in ["ja", "Ja.", "Nein!", "ok", "Ja bitte, mach das", "Passt so", "gut, danke"] {
            assert_eq!(difficulty(&signals(yes, &none)), Difficulty::Talk, "{yes}");
        }
        // a yes with a request in it, a question of two words, and the word inside another one
        for more in ["Ja, und stell einen Timer auf zehn Minuten", "Ja, warum", "Hauptstadt Frankreichs", "Jaguar"] {
            assert_eq!(difficulty(&signals(more, &none)), Difficulty::Hard, "{more}");
        }
        let en = Signals { lang: "en", ..signals("Yes please, do it", &none) };
        assert_eq!(difficulty(&en), Difficulty::Talk);
        let sad = |p| top("smalltalk_feeling_bad", p);
        assert_eq!(difficulty(&signals("Ich bin heute ziemlich müde und hatte einen langen Tag", &sad(0.99))), Difficulty::Talk);
        assert_eq!(difficulty(&signals("Ich bin heute ziemlich müde", &sad(0.5))), Difficulty::Hard, "the network is not sure");
        let long = "Mir geht es schlecht, weil ich mich gestern mit meiner Schwester gestritten habe und nicht weiß, wie es weitergeht";
        assert_eq!(difficulty(&signals(long, &sad(0.99))), Difficulty::Hard);
    }

    #[test]
    fn talk_goes_where_it_went_but_without_thinking() {
        let hi = top("smalltalk_greeting", 1.0);
        for (mode, reason) in [(Mode::Balanced, "talk"), (Mode::MostlyAi, "ai"), (Mode::AiFirst, "ai"), (Mode::OnlyAi, "ai")] {
            let d = route(&settings(mode), &signals("Hallo", &hi));
            assert_eq!((sent(&d), d.reason), (Some("off"), reason), "{mode:?}");
        }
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
        assert_eq!(sent(&d), Some("low"));
    }

    #[test]
    fn ai_first_sends_everything_to_the_model() {
        let s = settings(Mode::AiFirst);
        // the shopping sentence that once became an odd reminder goes to the model, which puts it on the list
        let l = top("list_add", 1.0);
        let d = route(&s, &signals("Wir brauchen für morgen noch Milch, Eier und Brot", &l));
        assert!(matches!(d.route, Route::Agent { .. }), "{d:?}");
        let f = top("flashlight_on", 1.0);
        assert_eq!(sent(&route(&s, &signals("Taschenlampe an", &f))), Some("off"));
    }

    #[test]
    fn almost_only_ai_keeps_only_the_easiest_commands_local() {
        let s = settings(Mode::MostlyAi);
        let next = top("school_room", 1.0);
        assert_eq!(route(&s, &signals("Zeige mir, wo ich als Nächstes hin muss", &next)).reason, "easy");
        let f = top("flashlight_on", 1.0);
        assert_eq!(route(&s, &signals("Taschenlampe an", &f)).route, Route::Local { offline: false });
        let week = top("school_timetable", 0.74);
        assert_eq!(sent(&route(&s, &signals("Zeig mir den Stundenplan für die Woche und ob ich Hausaufgaben habe", &week))), Some("low"));
        let n = top("note_add", 0.84);
        assert_eq!(sent(&route(&s, &signals("Schreib Alex, dass ich später komme", &n))), Some("off"));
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
        // what the shipped network gives for the sentence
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
    fn without_a_model_the_request_stays_local() {
        let mut s = settings(Mode::OnlyAi);
        s.model = None;
        let f = top("flashlight_on", 1.0);
        let d = route(&s, &signals("Taschenlampe an", &f));
        assert_eq!((d.route, d.reason), (Route::Local { offline: false }, "no_model"));
    }

    #[test]
    fn settings_of_an_earlier_version_are_refused() {
        let read = |json: &str| serde_json::from_str::<Settings>(json);
        let s = read(r#"{"mode": "only_ai", "model": {"provider": {"kind": "venice"}, "model": "m", "thinks": true, "levels": ["low"]}, "thinking": "low"}"#).unwrap();
        assert_eq!(s.thinking, Thinking::Level("low".into()));
        assert_eq!(read(r#"{"mode": "only_ai", "model": null, "thinking": "auto"}"#).unwrap().model, None);
        for old in [
            r#"{"mode": "only_ai", "thinking": "off", "tier": "auto"}"#,
            r#"{"mode": "only_ai", "thinking": "off", "private_only": false}"#,
            r#"{"mode": "only_ai", "thinking": "off", "models": {}}"#,
            r#"{"mode": "only_ai", "thinking": "off", "model": {"provider": {"kind": "venice"}, "model": "m", "private": true}}"#,
            r#"{"mode": "only_ai", "model": null}"#,
            r#"{"mode": "only_ai", "thinking": "turbo"}"#,
        ] {
            assert!(read(old).is_err(), "{old}");
        }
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
