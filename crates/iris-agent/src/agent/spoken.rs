//! What becomes of a turn when the user speaks while it runs: a sentence goes to the model before its next reply, a stop
//! ends the work.

use super::{Agent, Done, Executor, Outcome, Session};
use crate::events::Said;
use crate::inbox::{self, Inbox};
use crate::provider::{self, Message, Reply};
use crate::{veil, Result};
use iris_cloud::{Chunks, HttpRequest, HttpResponse, Transport};
use iris_core::tool::{Risk, Tool};

impl Done {
    /// Whether the action changed something, or may have: a result without `ok` leaves that open.
    pub(super) fn changed(&self) -> bool {
        self.risk != Risk::Read && self.result["ok"] != false
    }
}

impl Agent {
    /// Gives the model what the user has said since its last reply. It is a new sentence of the user like any other: the
    /// model has all its rounds again, and its first reply may decide about an open confirmation.
    pub(super) fn hear(&self, s: &mut Session, executor: &dyn Executor) {
        let words = s.inbox.take();
        if words.is_empty() {
            return;
        }
        // not once the model has read something beside its decision, before or behind it in that reply: whatever that says,
        // only the user can agree
        if std::mem::take(&mut s.undecided) && !s.read {
            // the words before these still wait for what they decide, so both count together
            words.iter().for_each(|text| s.said.extend(["\n", text]));
        } else {
            // nothing that was asked before is what these words answer
            let _ = self.desk.begin(executor.now_ms());
            s.said = words.join("\n");
        }
        s.messages.extend(words.into_iter().map(|content| Message::User { content }));
        s.explained = false;
        s.rounds = 0;
    }

    /// Ends a turn that the user has stopped. When something was changed, the model says once more, without tools, how far
    /// it got.
    ///
    /// `drafting`: a draft was being built, which the end of the turn gives up. What was only in it was never carried out,
    /// and the model is not asked how far it got: it would tell of changes that are gone.
    pub(super) fn conclude(&mut self, mut s: Session, drafting: bool) -> Outcome {
        self.informed = s.results;
        if drafting {
            s.done.retain(|done| done.result["preview"] != true);
            return Outcome::Stopped { text: None, done: s.done };
        }
        if !s.done.iter().any(Done::changed) || s.inbox.stops(2) {
            return Outcome::Stopped { text: None, done: s.done };
        }
        s.messages.extend(s.inbox.take().into_iter().map(|content| Message::User { content }));
        s.messages.push(Message::User { content: inbox::words(&s.lang).stopped.clone() });
        let text = self.ask(&mut s, &[], 2).ok().and_then(|reply| reply.text).filter(|_| !s.inbox.stops(2));
        let said = if text.is_some() { Said::Answer } else { Said::Dropped };
        s.events.close(text.as_deref(), said, true);
        Outcome::Stopped { text, done: s.done }
    }

    /// Sends the conversation with `tools` on offer. The reply breaks off when the user has stopped `stops` times.
    pub(super) fn ask(&mut self, s: &mut Session, tools: &[Tool], stops: usize) -> Result<Reply> {
        self.spent.ask(&s.fixed, &s.messages, tools);
        let transport = UntilStopped { transport: self.transport.as_ref(), inbox: s.inbox.clone(), stops };
        let m = &s.model;
        let reply = veil::around(s.veil.as_mut(), &s.messages, s.events.text(), |messages, on_text| match on_text {
            Some(sink) => provider::complete_streaming(&transport, &m.provider, &m.model, messages, tools, &s.options, sink),
            None => provider::complete(&transport, &m.provider, &m.model, messages, tools, &s.options),
        });
        // a reply that broke off names nothing, and stays one of the unknown rounds
        if let Some(usage) = reply.as_ref().ok().and_then(|reply| reply.usage) {
            self.spent.told(usage);
        }
        reply
    }
}

/// Tells the host to stop reading a reply that nobody waits for any more. Before its first piece the core cannot do that:
/// then the host breaks the connection off by itself.
struct UntilStopped<'a> {
    transport: &'a dyn Transport,
    inbox: Inbox,
    stops: usize,
}

impl Transport for UntilStopped<'_> {
    fn execute(&self, request: HttpRequest) -> iris_cloud::Result<HttpResponse> {
        self.transport.execute(request)
    }

    fn stream(&self, request: HttpRequest, on_chunk: Chunks) -> iris_cloud::Result<HttpResponse> {
        let (inbox, stops) = (self.inbox.clone(), self.stops);
        self.transport.stream(request, std::sync::Arc::new(move |bytes: &[u8]| !inbox.stops(stops) && on_chunk(bytes)))
    }
}
