//! The model's answers of a case, `evals/cassettes/<name>.json`: played back by default, recorded with `--record`.
//!
//! Each answer is stored with the request it answers: the names of the tools on offer and every message, the system
//! instruction with the clock and the memory included. Playing back, a request that differs from the stored one (other tools, another history, a
//! tool that returned something else) stops the case with an error that shows the request as it is now. The API key
//! never reaches a cassette: the recorder adds it to the outgoing request for the provider's own host only and keeps
//! only the request's body and the response.

use iris_ffi::{Http, HttpHeader, HttpRequest, HttpResponse, HttpSink};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// How the answers came about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// Written by hand: the case's checks and the cassette's format are tested, not a model.
    HandBuilt,
    /// Recorded from a real model with `--record`.
    Recorded,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cassette {
    pub source: Source,
    /// For the reader: why the cassette is as it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The model the answers came from (a hand-built cassette names a model that does not exist).
    pub model: String,
    /// The setting for thinking (`auto`, `off`, `on` or a level). "": none, as in hand-built cassettes; it plays as `off`.
    #[serde(default)]
    pub level: String,
    /// What the catalog said about the model's thinking when it was recorded.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thinks: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<String>,
    /// The model's price from the catalog when it was recorded; none when the catalog gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<super::price::Price>,
    /// When it was recorded (UTC, RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded: Option<String>,
    pub interactions: Vec<Interaction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interaction {
    /// `{"tools": [names], "messages": [...]}` of the request this answers ([`request_key`]).
    pub request: Value,
    /// What the request said about thinking ([`sent_level`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    pub status: u16,
    /// The response body: a JSON value as it was, or the text of an event stream.
    pub body: Value,
}

impl Interaction {
    fn bytes(&self) -> Vec<u8> {
        match &self.body {
            Value::String(text) => text.clone().into_bytes(),
            Value::Null => Vec::new(),
            other => other.to_string().into_bytes(),
        }
    }

    /// Why this response is the provider failing rather than the model answering: a status other than 2xx (a level
    /// the model does not know, a server error), or an error object in place of the answer, as some providers send
    /// with a 200. `None` for an answer of the model, however wrong.
    pub fn provider_failure(&self) -> Option<String> {
        if !(200..=299).contains(&self.status) {
            return Some(format!("the provider answered HTTP {}", self.status));
        }
        let error = |v: &Value| v.get("error").is_some_and(|e| !e.is_null());
        let failed = match &self.body {
            Value::String(text) => text.lines().filter_map(|l| l.strip_prefix("data:")).filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok()).any(|v| error(&v)),
            other => error(other),
        };
        failed.then(|| "the provider answered with an error".to_string())
    }

    /// Input and output tokens from the response's `usage`, if it has one (a stream has it in a late event).
    pub fn usage(&self) -> Option<(u64, u64)> {
        let read = |v: &Value| Some((v.pointer("/usage/prompt_tokens")?.as_u64()?, v.pointer("/usage/completion_tokens")?.as_u64()?));
        match &self.body {
            Value::String(text) => text.lines().rev().filter_map(|l| l.strip_prefix("data:")).filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok()).find_map(|v| read(&v)),
            other => read(other),
        }
    }
}

impl Cassette {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("no cassette at {}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Writes the cassette. Refuses, and writes nothing, when `secret` appears anywhere in it.
    pub fn save(&self, path: &Path, secret: &str) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())? + "\n";
        if !secret.is_empty() && text.contains(secret) {
            return Err("the recording contains the API key; nothing was written".into());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// What identifies a request to the model: the tools on offer (sorted names) and every message, the system instruction
/// included, so a changed instruction or memory shows. The tools' descriptions are not compared.
pub fn request_key(body: &[u8]) -> Result<Value, String> {
    let body: Value = serde_json::from_slice(body).map_err(|e| format!("the request is no JSON: {e}"))?;
    let mut tools: Vec<&str> = body["tools"].as_array().into_iter().flatten().filter_map(|t| t.pointer("/function/name")?.as_str()).collect();
    tools.sort_unstable();
    let messages: Vec<&Value> = body["messages"].as_array().into_iter().flatten().collect();
    Ok(json!({"tools": tools, "messages": messages}))
}

/// What a request to Venice says about thinking: `off` or a level. `None`: nothing, the model does as it likes.
pub fn sent_level(body: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(body).ok()?;
    if body.pointer("/reasoning/enabled") == Some(&Value::Bool(false)) {
        return Some("off".into());
    }
    body.pointer("/reasoning/effort")?.as_str().map(str::to_string)
}

/// Says how `now` differs from the stored request `then`.
fn difference(then: &Value, now: &Value) -> String {
    if then["tools"] != now["tools"] {
        return format!("other tools: stored {}, now {}", then["tools"], now["tools"]);
    }
    let (a, b) = (then["messages"].as_array().cloned().unwrap_or_default(), now["messages"].as_array().cloned().unwrap_or_default());
    match a.iter().zip(&b).position(|(x, y)| x != y) {
        Some(i) => format!("message {} differs: stored {}, now {}", i + 1, a[i], b[i]),
        None => format!("stored {} messages, now {}", a.len(), b.len()),
    }
}

/// Plays a cassette back as the model's host: no network. Clones share the cassette and its place in it.
#[derive(Clone)]
pub struct Replay {
    cassette: Arc<Cassette>,
    state: Arc<Mutex<ReplayState>>,
}

#[derive(Default)]
struct ReplayState {
    next: usize,
    problem: Option<String>,
    /// Rebuilding: the requests as they are now with their level, in order, instead of comparing them.
    rebuild: Option<Vec<(Value, Option<String>)>>,
}

impl Replay {
    pub fn new(cassette: Cassette) -> Self {
        Self { cassette: Arc::new(cassette), state: Arc::default() }
    }

    /// Plays the answers back in order without comparing the requests, and keeps the requests as they are now
    /// ([`Replay::rebuilt`]): for hand-built cassettes after a change to the instruction or a tool result.
    pub fn rebuilding(cassette: Cassette) -> Self {
        let replay = Self::new(cassette);
        replay.state.lock().unwrap().rebuild = Some(Vec::new());
        replay
    }

    /// The cassette with the requests of the rebuilding run, once every answer was asked for.
    pub fn rebuilt(&self) -> Result<Cassette, String> {
        self.finish()?;
        let requests = self.state.lock().unwrap().rebuild.clone().ok_or("this replay did not rebuild")?;
        let mut cassette = (*self.cassette).clone();
        for (interaction, now) in cassette.interactions.iter_mut().zip(requests) {
            (interaction.request, interaction.level) = now;
        }
        Ok(cassette)
    }

    pub fn cassette(&self) -> &Cassette {
        &self.cassette
    }

    /// The first request that did not match, if one did not.
    pub fn problem(&self) -> Option<String> {
        self.state.lock().unwrap().problem.clone()
    }

    /// After the case: a mismatch, or answers that were never asked for.
    pub fn finish(&self) -> Result<(), String> {
        let s = self.state.lock().unwrap();
        if let Some(p) = &s.problem {
            return Err(p.clone());
        }
        let n = self.cassette.interactions.len();
        if s.next < n {
            return Err(format!("the cassette has {n} answers, the case asked for {}: it is stale, record or build it again", s.next));
        }
        Ok(())
    }

    fn answer(&self, request: &HttpRequest) -> Result<&Interaction, ()> {
        let mut s = self.state.lock().unwrap();
        if s.problem.is_some() {
            return Err(());
        }
        let i = s.next;
        let rebuild = s.rebuild.is_some();
        let found = request_key(&request.body).and_then(|key| match self.cassette.interactions.get(i) {
            None => Err(format!("request {} is not in the cassette, which has {i} answers; the request is {key}", i + 1)),
            Some(stored) if rebuild => {
                s.rebuild.get_or_insert_with(Vec::new).push((key, sent_level(&request.body)));
                Ok(stored)
            }
            Some(stored) if stored.request != key => Err(format!("request {} does not match the cassette: {}; the request is {key}", i + 1, difference(&stored.request, &key))),
            Some(stored) if stored.level != sent_level(&request.body) => {
                Err(format!("request {} does not match the cassette: thinking stored {:?}, now {:?}", i + 1, stored.level, sent_level(&request.body)))
            }
            Some(stored) => Ok(stored),
        });
        match found {
            Ok(stored) => {
                s.next += 1;
                Ok(stored)
            }
            Err(p) => {
                s.problem = Some(p);
                Err(())
            }
        }
    }
}

/// A transport failure for the core (status 0): the case then ends, and the eval reports why.
fn broken() -> HttpResponse {
    HttpResponse { status: 0, headers: Vec::new(), body: Vec::new() }
}

impl Http for Replay {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        match self.answer(&request) {
            Ok(stored) => HttpResponse { status: stored.status, headers: Vec::new(), body: stored.bytes() },
            Err(()) => broken(),
        }
    }

    fn stream(&self, request: HttpRequest, sink: Arc<HttpSink>) -> HttpResponse {
        match self.answer(&request) {
            Ok(stored) => {
                sink.chunk(stored.bytes());
                HttpResponse { status: stored.status, headers: Vec::new(), body: Vec::new() }
            }
            Err(()) => broken(),
        }
    }
}

/// Where recorded requests really go: Venice over the network ([`super::venice`]), or a fake one in tests.
pub trait Upstream: Send + Sync {
    /// Sends `request` (its headers include the key) and hands the body to `on_chunk` as it arrives; stops reading
    /// when `on_chunk` answers false. Returns the status.
    fn send(&self, request: &HttpRequest, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Result<u16, String>;
}

/// The host of a recording: adds the API key for the provider's own host, passes everything on and keeps each
/// request's key with its response. Clones share what was recorded.
#[derive(Clone)]
pub struct Recorder {
    upstream: Arc<dyn Upstream>,
    key: String,
    /// The only host that gets the key.
    host: String,
    state: Arc<Mutex<(Vec<Interaction>, Option<String>)>>,
}

impl Recorder {
    pub fn new(upstream: Arc<dyn Upstream>, key: String, host: &str) -> Self {
        Self { upstream, key, host: host.to_string(), state: Arc::default() }
    }

    pub fn problem(&self) -> Option<String> {
        self.state.lock().unwrap().1.clone()
    }

    pub fn interactions(&self) -> Vec<Interaction> {
        self.state.lock().unwrap().0.clone()
    }

    fn record(&self, mut request: HttpRequest, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Option<(u16, Vec<u8>)> {
        let key = match request_key(&request.body) {
            Ok(k) => k,
            Err(e) => {
                self.state.lock().unwrap().1.get_or_insert(e);
                return None;
            }
        };
        let level = sent_level(&request.body);
        let own_host = url::Url::parse(&request.url).is_ok_and(|u| u.scheme() == "https" && u.host_str() == Some(self.host.as_str()));
        if own_host {
            request.headers.push(HttpHeader { name: "Authorization".into(), value: format!("Bearer {}", self.key) });
        }
        let mut body = Vec::new();
        let sent = self.upstream.send(&request, &mut |bytes| {
            body.extend_from_slice(bytes);
            on_chunk(bytes)
        });
        match sent {
            Ok(status) => {
                let text = String::from_utf8_lossy(&body).into_owned();
                let stored = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
                self.state.lock().unwrap().0.push(Interaction { request: key, level, status, body: stored });
                Some((status, body))
            }
            Err(e) => {
                self.state.lock().unwrap().1.get_or_insert(format!("the request to the model failed: {e}"));
                None
            }
        }
    }
}

impl Http for Recorder {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        match self.record(request, &mut |_| true) {
            Some((status, body)) => HttpResponse { status, headers: Vec::new(), body },
            None => broken(),
        }
    }

    fn stream(&self, request: HttpRequest, sink: Arc<HttpSink>) -> HttpResponse {
        match self.record(request, &mut |bytes| sink.chunk(bytes.to_vec())) {
            Some((status, _)) => HttpResponse { status, headers: Vec::new(), body: Vec::new() },
            None => broken(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_of_a_request_is_its_tools_and_messages() {
        let body = json!({"model": "m", "tools": [{"function": {"name": "timer_set"}}, {"function": {"name": "load_module"}}], "messages": [{"role": "system", "content": "Heute ist Mittwoch"}, {"role": "user", "content": "Timer"}]});
        let key = request_key(body.to_string().as_bytes()).unwrap();
        assert_eq!(key, json!({"tools": ["load_module", "timer_set"], "messages": [{"role": "system", "content": "Heute ist Mittwoch"}, {"role": "user", "content": "Timer"}]}));
        let other = json!({"tools": ["load_module", "timer_set"], "messages": [{"role": "system", "content": "Heute ist Mittwoch"}, {"role": "user", "content": "Wecker"}]});
        assert!(difference(&key, &other).starts_with("message 2 differs"));
        let memory = json!({"tools": ["load_module", "timer_set"], "messages": [{"role": "system", "content": "Heute ist Mittwoch. Was du über den Nutzer weißt: ..."}, {"role": "user", "content": "Timer"}]});
        assert!(difference(&key, &memory).starts_with("message 1 differs"), "a changed instruction shows");
        assert!(difference(&key, &json!({"tools": [], "messages": []})).starts_with("other tools"));
    }

    struct Headers(Mutex<Vec<Vec<String>>>);

    impl Upstream for Headers {
        fn send(&self, request: &HttpRequest, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Result<u16, String> {
            self.0.lock().unwrap().push(request.headers.iter().map(|h| format!("{}: {}", h.name, h.value)).collect());
            on_chunk(br#"{"choices":[{"message":{"content":"ok"}}]}"#);
            Ok(200)
        }
    }

    #[test]
    fn the_key_goes_to_the_providers_own_host_only() {
        let upstream = Arc::new(Headers(Mutex::default()));
        let recorder = Recorder::new(upstream.clone(), "k3y".into(), "api.venice.ai");
        for url in ["https://api.venice.ai/api/v1/chat/completions", "http://api.venice.ai/api/v1/chat/completions", "https://api.venice.ai.example.com/v1", "https://example.com/api.venice.ai/"] {
            let r = recorder.execute(HttpRequest { method: "POST".into(), url: url.into(), headers: Vec::new(), body: br#"{"messages":[]}"#.to_vec() });
            assert_eq!(r.status, 200);
        }
        let seen = upstream.0.lock().unwrap();
        assert_eq!(seen[0], ["Authorization: Bearer k3y"]);
        assert!(seen[1..].iter().all(Vec::is_empty), "{seen:?}");
        assert_eq!(recorder.interactions().len(), 4);
        assert!(!serde_json::to_string(&recorder.interactions()).unwrap().contains("k3y"));
    }

    #[test]
    fn usage_is_read_from_a_body_or_a_stream() {
        let i = |body: Value| Interaction { request: Value::Null, level: None, status: 200, body };
        assert_eq!(i(json!({"choices": [], "usage": {"prompt_tokens": 1200, "completion_tokens": 40}})).usage(), Some((1200, 40)));
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n";
        assert_eq!(i(Value::String(sse.into())).usage(), Some((7, 2)));
        assert_eq!(i(json!({"choices": []})).usage(), None);
    }

    #[test]
    fn a_provider_failure_is_told_from_an_answer_of_the_model() {
        let i = |status: u16, body: Value| Interaction { request: Value::Null, level: None, status, body };
        assert_eq!(i(400, json!({"error": {"message": "unknown reasoning level"}})).provider_failure(), Some("the provider answered HTTP 400".into()));
        assert_eq!(i(500, Value::Null).provider_failure(), Some("the provider answered HTTP 500".into()));
        let failed = Some("the provider answered with an error".to_string());
        assert_eq!(i(200, json!({"error": {"code": 500, "message": "upstream"}})).provider_failure(), failed);
        assert_eq!(i(200, Value::String("data: {\"error\":{\"message\":\"overloaded\"}}\n\n".into())).provider_failure(), failed);
        // an answer, however useless, is the model's
        assert_eq!(i(200, json!({"choices": [{"message": {"content": "  "}}], "error": null})).provider_failure(), None);
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"error\"}}]}\n\ndata: [DONE]\n\n";
        assert_eq!(i(200, Value::String(sse.into())).provider_failure(), None);
    }
}
