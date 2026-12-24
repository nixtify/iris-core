//! What was said and done last, for "say that again" and "do that again".

use super::Engine;
use crate::reply::{Reply, ReplyKind};
use crate::text::Utterance;

/// What a sentence wants once more, when the core still has it.
enum Again {
    /// "Say that again": the last answer.
    Answer(String),
    /// "Do that again": the last request, with its language.
    Request(String, String),
}

impl Engine {
    /// Answers one utterance said or typed in the language `code`. All it changes is one step for "undo", also when it
    /// repeats an earlier request.
    pub fn process(&mut self, text: &str, code: &str) -> Reply {
        // "do that again" stands for the request it repeats, and that one is remembered: it never repeats itself
        let (text, code) = match self.again(text, code) {
            Some(Again::Answer(last)) => {
                let mut r = Reply::done(last);
                r.skill = "core".into();
                r.intent = "say_again".into();
                return r;
            }
            Some(Again::Request(text, code)) => {
                self.pending = None;
                (text, code)
            }
            None => (text.to_string(), code.to_string()),
        };
        if let Some(reply) = self.correct_last(&text, &code) {
            return reply;
        }
        let asked = self.pending.as_ref().map(|p| (self.skills[p.skill].manifest.id.clone(), p.intent.clone()));
        let step = self.begin_step();
        let reply = self.within(step, |engine| engine.answer(&text, &code));
        // the answer to a question ("5 minutes") is no request that could run again
        let answers = asked.is_some_and(|(skill, intent)| skill == reply.skill && intent == reply.intent);
        self.can_be_corrected(&text, &code, step, &reply, answers);
        self.end_step(step);
        if reply.kind == ReplyKind::Unhandled {
            return reply;
        }
        self.last_reply = Some(reply.text.clone());
        if reply.skill != "core" {
            self.remember_act(&reply);
            if reply.kind != ReplyKind::Question {
                self.last_request = (!answers).then_some((text, code));
            }
        }
        reply
    }

    /// Whether `text` asks for the last answer or the last request once more, and the core still has it: then
    /// [`Engine::process`] repeats it.
    pub fn can_repeat(&self, text: &str, code: &str) -> bool {
        self.again(text, code).is_some()
    }

    fn again(&self, text: &str, code: &str) -> Option<Again> {
        let dialog = &self.langs.get(code).or_else(|| self.langs.get("en"))?.dialog;
        let words = Utterance::words(text).join(" ");
        if let Some(last) = self.last_reply.as_ref().filter(|_| dialog.is_say_again(&words)) {
            return Some(Again::Answer(last.clone()));
        }
        self.last_request.as_ref().filter(|_| dialog.is_repeat(&words)).map(|(text, code)| Again::Request(text.clone(), code.clone()))
    }

    /// Something other than the core spoke last, the model or another part of the app:
    /// what the core said or was asked before is no longer "the last".
    pub fn answered_elsewhere(&mut self) {
        self.last_reply = None;
        self.last_request = None;
        self.correctable = None;
    }
}
