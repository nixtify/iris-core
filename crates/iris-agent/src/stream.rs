//! A streamed chat completion (server-sent events, `stream: true`), put together as it arrives: the text so far goes
//! to the host at once, and the finished reply is checked exactly like an unstreamed one ([`crate::provider::parse_value`]).
//! Network chunks may end anywhere, inside a line or a character.

use crate::provider::{parse_reply, parse_value, status_error, MAX_REPLY_BYTES, MAX_REPLY_CALLS};
use crate::thinking::{certain, is_unmarked};
use crate::{Error, Reply, Result, Usage};
use serde_json::{json, Value};
use std::sync::Arc;

/// Longest line of the event stream.
const MAX_LINE: usize = 1024 * 1024;

/// Gets the answer text so far, whole each time, without the model's thinking (`thinking.rs`).
pub type TextSink = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Call {
    id: String,
    name: String,
    arguments: String,
}

impl Call {
    /// Whether the arguments are whole: a JSON object.
    fn complete(&self) -> bool {
        serde_json::from_str::<Value>(&self.arguments).is_ok_and(|v| v.is_object())
    }

    /// Whether a piece says this whole call once more: its id, its function and all of its arguments.
    fn repeated_by(&self, id: &str, name: &str, arguments: &str) -> bool {
        !id.is_empty() && id == self.id && name == self.name && arguments == self.arguments && self.complete()
    }
}

/// A reply put together, with what its stream told besides.
pub(crate) struct Streamed {
    pub reply: Reply,
    /// The text as it came: with what the model thought in it.
    pub text: String,
    /// The model came to the end of an answer: neither the token limit nor the connection cut it off, and it calls no tool.
    pub finished: bool,
    /// Its text could still be a thought when it ended.
    pub held: bool,
}

pub struct Assembler {
    on_text: TextSink,
    pending: Vec<u8>,
    /// The body while no event came: a server that ignores `stream` answers with plain JSON.
    raw: Vec<u8>,
    total: usize,
    data: String,
    events: usize,
    text: String,
    shown: String,
    /// The text may begin inside a thought that nothing marks: it is not shown before that is clear.
    held: bool,
    calls: Vec<Call>,
    finish: Option<String>,
    /// The server sent its last event, `[DONE]`.
    ended: bool,
    error: Option<u64>,
    usage: Option<Usage>,
    over: bool,
}

impl Assembler {
    pub fn new(on_text: TextSink) -> Self {
        Self::holding(on_text, false)
    }

    /// `held`: the reply may begin inside a thought although it does not say so.
    pub(crate) fn holding(on_text: TextSink, held: bool) -> Self {
        Self { on_text, pending: Vec::new(), raw: Vec::new(), total: 0, data: String::new(), events: 0, text: String::new(), shown: String::new(), held, calls: Vec::new(), finish: None, ended: false, error: None, usage: None, over: false }
    }

    /// Takes the next bytes. `false`: stop reading, the reply is too large or broken.
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        if self.over {
            return false;
        }
        self.total += bytes.len();
        if self.total > iris_cloud::MAX_HTTP_BYTES {
            self.over = true;
            return false;
        }
        if self.events == 0 {
            self.raw.extend_from_slice(bytes);
        }
        self.pending.extend_from_slice(bytes);
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let Ok(line) = std::str::from_utf8(&line) else {
                self.over = true;
                return false;
            };
            self.line(line.trim_end_matches(['\n', '\r']));
            if self.over {
                return false;
            }
        }
        if self.pending.len() > MAX_LINE {
            self.over = true;
        }
        !self.over
    }

    fn line(&mut self, line: &str) {
        if line.is_empty() {
            let data = std::mem::take(&mut self.data);
            if !data.is_empty() {
                self.event(&data);
            }
        } else if let Some(data) = line.strip_prefix("data:") {
            if !self.data.is_empty() {
                self.data.push('\n');
            }
            self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
            if self.data.len() > MAX_LINE {
                self.over = true;
            }
        }
        // comments (": OPENROUTER PROCESSING"), event names and ids carry nothing for the reply
    }

    fn event(&mut self, data: &str) {
        if self.events == 0 {
            self.raw = Vec::new();
        }
        self.events += 1;
        if data == "[DONE]" {
            self.ended = true;
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            self.over = true;
            return;
        };
        if let Some(e) = v.get("error") {
            self.error = Some(e.get("code").and_then(Value::as_u64).unwrap_or(0));
            return;
        }
        // in the last event, which can come without choices; a server that counts along names the sum so far each time
        self.usage = Usage::of(&v).or(self.usage);
        let Some(choice) = v.pointer("/choices/0") else { return };
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish = Some(reason.to_string());
        }
        let Some(delta) = choice.get("delta") else { return };
        // a server that sends the thinking in a field of its own leaves none in the text
        if ["reasoning_content", "reasoning"].iter().any(|k| delta.get(k).and_then(Value::as_str).is_some_and(|t| !t.is_empty())) {
            self.held = false;
        }
        if let Some(text) = delta.get("content").and_then(Value::as_str) {
            self.text.push_str(text);
            if self.text.len() > MAX_REPLY_BYTES {
                self.over = true;
                return;
            }
            self.show(certain(&self.text, self.held));
        }
        for call in delta.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
            self.call(call);
        }
    }

    fn show(&mut self, text: String) {
        if text != self.shown {
            (self.on_text)(&text);
            self.shown = text;
        }
    }

    /// Whether a piece without an index begins a new call: it brings a new id, it names another function than the last
    /// call, or it names the same one with arguments of its own although the last call is complete (two whole calls with
    /// the same id, or without any). A last piece with the name but without arguments begins none: the action would run
    /// twice.
    fn starts_call(&self, id: &str, name: &str, arguments: &str) -> bool {
        let Some(last) = self.calls.last() else { return true };
        if !id.is_empty() && !self.calls.iter().any(|c| c.id == id) {
            return true;
        }
        if name.is_empty() || last.name.is_empty() {
            return false;
        }
        name != last.name || (!arguments.trim().is_empty() && last.complete())
    }

    fn call(&mut self, call: &Value) {
        let id = call.get("id").and_then(Value::as_str).unwrap_or_default();
        let name = call.pointer("/function/name").and_then(Value::as_str).unwrap_or_default();
        let arguments = match call.pointer("/function/arguments") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Object(o)) => Value::Object(o.clone()).to_string(),
            _ => String::new(),
        };
        let index = call.get("index").and_then(Value::as_u64);
        // a server without an index that closes the call by sending all of it again: nothing new
        if index.is_none() && self.calls.last().is_some_and(|last| last.repeated_by(id, name, &arguments)) {
            return;
        }
        // the index says which call a piece belongs to; a server without it sends each call whole
        let index = match index {
            Some(i) => i as usize,
            None if self.starts_call(id, name, &arguments) => self.calls.len(),
            None => self.calls.len().saturating_sub(1),
        };
        if index >= MAX_REPLY_CALLS {
            self.over = true;
            return;
        }
        while self.calls.len() <= index {
            self.calls.push(Call::default());
        }
        let c = &mut self.calls[index];
        if !id.is_empty() {
            c.id = id.to_string();
        }
        // the name comes whole with the call's first piece; a server that repeats it must not double it
        if c.name.is_empty() {
            c.name = name.to_string();
        }
        c.arguments.push_str(&arguments);
        if c.name.len() > 200 || c.arguments.len() > MAX_REPLY_BYTES {
            self.over = true;
        }
    }

    /// The reply, once the response with `status` has ended.
    pub fn finish(self, status: u16) -> Result<Reply> {
        self.finish_streamed(status).map(|s| s.reply)
    }

    pub(crate) fn finish_streamed(mut self, status: u16) -> Result<Streamed> {
        if !(200..=299).contains(&status) {
            return Err(status_error(status));
        }
        if self.over {
            return Err(Error::Limit);
        }
        // a stream that ends without its last line break or blank line
        if !self.pending.is_empty() {
            let rest = std::mem::take(&mut self.pending);
            let Ok(line) = std::str::from_utf8(&rest) else { return Err(Error::Protocol) };
            self.line(line.trim_end_matches('\r'));
        }
        if !self.data.is_empty() {
            let data = std::mem::take(&mut self.data);
            self.event(&data);
        }
        if self.over {
            return Err(Error::Limit);
        }
        if self.events == 0 {
            let reply = parse_reply(&self.raw)?;
            if !self.held {
                self.show(reply.text.clone().unwrap_or_default());
            }
            return Ok(Streamed { reply, text: String::new(), finished: true, held: false });
        }
        if let Some(code) = self.error {
            return Err(if code > 0 { status_error(code as u16) } else { Error::Protocol });
        }
        let calls: Vec<Value> = self.calls.iter().map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.arguments}})).collect();
        let text = if self.text.is_empty() { Value::Null } else { Value::String(self.text.clone()) };
        let mut reply = parse_value(&json!({"choices": [{"message": {"content": text, "tool_calls": calls}, "finish_reason": self.finish}]}))?;
        reply.usage = self.usage;
        let finished = reply.tool_calls.is_empty() && self.finish.as_deref().map_or(self.ended, |f| !matches!(f, "length" | "content_filter" | "tool_calls"));
        let held = self.held && is_unmarked(&self.text);
        // what was held back is clear now, unless the reply ended where a thought may be all there is
        if finished || !held {
            self.show(reply.text.clone().unwrap_or_default());
        }
        Ok(Streamed { reply, text: self.text, finished, held })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn sink() -> (TextSink, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        (Arc::new(move |t: &str| s.lock().unwrap().push(t.to_string())), seen)
    }

    fn event(v: Value) -> String {
        format!("data: {v}\n\n")
    }

    fn delta(d: Value) -> String {
        event(json!({"choices": [{"index": 0, "delta": d, "finish_reason": null}]}))
    }

    /// Feeds `body` in pieces of `size` bytes, as a network would cut it.
    fn run(body: &str, size: usize) -> (Result<Reply>, Vec<String>) {
        let (on_text, seen) = sink();
        let mut a = Assembler::new(on_text);
        for piece in body.as_bytes().chunks(size) {
            assert!(a.feed(piece));
        }
        let r = a.finish(200);
        let seen = seen.lock().unwrap().clone();
        (r, seen)
    }

    #[test]
    fn the_text_arrives_piece_by_piece_and_the_reply_is_whole_however_the_network_cuts_it() {
        let body = [
            ": OPENROUTER PROCESSING\n\n".to_string(),
            delta(json!({"role": "assistant", "content": "Morgen wird es "})),
            delta(json!({"content": "sonnig, höchstens 14 Grad."})),
            event(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]})),
            // `stream_options.include_usage`: a last event without choices, only the tokens used
            event(json!({"choices": [], "usage": {"prompt_tokens": 812, "completion_tokens": 12}})),
            "data: [DONE]\n\n".to_string(),
        ]
        .concat();
        for size in [1, 3, 7, body.len()] {
            let (reply, seen) = run(&body, size);
            let reply = reply.unwrap();
            assert_eq!(reply.text.as_deref(), Some("Morgen wird es sonnig, höchstens 14 Grad."));
            assert!(reply.tool_calls.is_empty() && !reply.truncated);
            assert_eq!(seen, ["Morgen wird es", "Morgen wird es sonnig, höchstens 14 Grad."]);
        }
    }

    #[test]
    fn tool_calls_are_put_together_from_their_pieces() {
        let body = [
            delta(json!({"tool_calls": [{"index": 0, "id": "c1", "type": "function", "function": {"name": "timer_set", "arguments": ""}}]})),
            delta(json!({"tool_calls": [{"index": 0, "function": {"arguments": "{\"seconds\":"}}]})),
            delta(json!({"tool_calls": [{"index": 0, "function": {"arguments": " 600}"}}, {"index": 1, "id": "c2", "function": {"name": "flashlight_set", "arguments": "{\"on\": true}"}}]})),
            event(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]})),
            "data: [DONE]\n\n".to_string(),
        ]
        .concat();
        let (reply, seen) = run(&body, 5);
        let reply = reply.unwrap();
        assert!(seen.is_empty() && reply.text.is_none());
        let calls: Vec<(&str, &str, &str)> = reply.tool_calls.iter().map(|c| (c.id.as_str(), c.function.name.as_str(), c.function.arguments.as_str())).collect();
        assert_eq!(calls, [("c1", "timer_set", "{\"seconds\": 600}"), ("c2", "flashlight_set", "{\"on\": true}")]);
    }

    #[test]
    fn calls_without_an_index_are_whole_and_thinking_is_never_shown() {
        let body = [
            delta(json!({"content": "<think>Der Nutzer will"})),
            delta(json!({"content": " einen Timer.</think>Mach ich."})),
            delta(json!({"tool_calls": [{"id": "a", "function": {"name": "timer_set", "arguments": "{\"seconds\": 60}"}}]})),
            delta(json!({"tool_calls": [{"id": "b", "function": {"name": "clock_time", "arguments": "{}"}}]})),
        ]
        .concat();
        let (reply, seen) = run(&body, 4);
        let reply = reply.unwrap();
        assert_eq!(seen, ["Mach ich."]);
        assert_eq!(reply.text.as_deref(), Some("Mach ich."));
        assert_eq!(reply.tool_calls.iter().map(|c| c.function.name.as_str()).collect::<Vec<_>>(), ["timer_set", "clock_time"]);
    }

    #[test]
    fn whole_calls_without_an_index_stay_apart_when_their_ids_do_not_tell_them() {
        let piece = |id: &str, name: &str, args: &str| delta(json!({"tool_calls": [{"id": id, "function": {"name": name, "arguments": args}}]}));
        let read = |body: String| -> Vec<(String, String, String)> {
            let reply = run(&body, 6).0.unwrap();
            reply.tool_calls.into_iter().map(|c| (c.id, c.function.name, c.function.arguments)).collect()
        };
        let call = |id: &str, name: &str, args: &str| (id.to_string(), name.to_string(), args.to_string());
        for id in ["", "a"] {
            let first = if id.is_empty() { "call_0" } else { "a" };
            let got = read([piece(id, "weather_show", "{\"date\":\"2026-11-19\"}"), piece(id, "weather_show", "{\"date\":\"2026-11-20\"}"), piece(id, "clock_time", "")].concat());
            assert_eq!(got, [call(first, "weather_show", "{\"date\":\"2026-11-19\"}"), call("call_1", "weather_show", "{\"date\":\"2026-11-20\"}"), call("call_2", "clock_time", "")]);
        }
        let got = read([piece("a", "clock_time", "{}"), piece("a", "clock_date", "{}")].concat());
        assert_eq!(got, [call("a", "clock_time", "{}"), call("call_1", "clock_date", "{}")]);
        // a server that repeats the name with every piece still sends one call
        let got = read([piece("a", "timer_set", ""), piece("a", "timer_set", "{\"seconds\":"), piece("", "timer_set", " 60}")].concat());
        assert_eq!(got, [call("a", "timer_set", "{\"seconds\": 60}")]);
    }

    #[test]
    fn a_last_piece_that_brings_nothing_new_is_no_second_call() {
        // without an index; a second `entry_undo` would take back a change nobody wanted taken back
        for (name, args) in [("school_timetable", "{\"days\":2}"), ("entry_undo", "{}")] {
            let piece = |id: &str, args: Value| delta(json!({"tool_calls": [{"id": id, "function": {"name": name, "arguments": args}}]}));
            for last in [piece("a", json!("")), piece("", json!("")), piece("a", json!(" \n")), piece("a", Value::Null), piece("a", json!(args))] {
                let calls = run(&[piece("a", json!(args)), last.clone()].concat(), 6).0.unwrap().tool_calls;
                let got: Vec<(&str, &str)> = calls.iter().map(|c| (c.id.as_str(), c.function.arguments.trim())).collect();
                assert_eq!(got, [("a", args)], "{name}, last piece {last}");
            }
        }
    }

    #[test]
    fn an_error_in_the_stream_a_bad_status_and_a_plain_json_answer() {
        let (reply, _) = run(&event(json!({"error": {"code": 429, "message": "slow down"}})), 8);
        assert_eq!(reply, Err(Error::RateLimit));
        let (on_text, _) = sink();
        let mut a = Assembler::new(on_text);
        a.feed(br#"{"error": {"code": 401}}"#);
        assert_eq!(a.finish(401), Err(Error::Authentication));
        // a server that ignores stream: true
        let (reply, seen) = run(r#"{"choices": [{"message": {"content": "Hallo!"}, "finish_reason": "stop"}]}"#, 6);
        assert_eq!(reply.unwrap().text.as_deref(), Some("Hallo!"));
        assert_eq!(seen, ["Hallo!"], "whole, and before what it calls");
        let (reply, _) = run(&delta(json!({"content": "abgeschnit"})).replace("\n\n", ""), 3);
        assert_eq!(reply.unwrap().text.as_deref(), Some("abgeschnit"));
    }

    #[test]
    fn too_many_calls_or_broken_bytes_stop_the_reading() {
        let (on_text, _) = sink();
        let mut a = Assembler::new(on_text);
        let call = delta(json!({"tool_calls": [{"index": MAX_REPLY_CALLS, "id": "x", "function": {"name": "clock_time"}}]}));
        assert!(!a.feed(call.as_bytes()));
        assert_eq!(a.finish(200), Err(Error::Limit));
        let (on_text, _) = sink();
        let mut a = Assembler::new(on_text);
        assert!(!a.feed(b"data: \xff\xfe\n"));
    }
}
