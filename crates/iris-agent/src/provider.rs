//! OpenAI-compatible chat completions with native tool calling: the request body, the reply and the provider's
//! status codes, for OpenRouter, Venice (its private and anonymized models; end-to-end encrypted models take no tools)
//! and any server the user names (Custom).

use crate::stream::{Assembler, Streamed, TextSink};
use crate::{thinking, Error, Result, Usage};
use iris_cloud::plain::{strip_thinking, validate_plain_model_id, Reasoning};
use iris_cloud::{HttpRequest, Transport};
use iris_core::tool::Tool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

pub const OPENROUTER: &str = "https://openrouter.ai/api/v1";
/// Largest serialized conversation sent in one request.
pub const MAX_REQUEST_BYTES: usize = 128 * 1024;
/// Largest reply text taken from a model.
pub const MAX_REPLY_BYTES: usize = 128 * 1024;
/// Most tool calls of one reply that are carried out. The model is told `too_many_calls` for each further one and can
/// make it again in the next round.
pub const MAX_TOOL_CALLS: usize = 8;
/// Most tool calls one reply may hold at all; a reply with more is broken.
pub const MAX_REPLY_CALLS: usize = 32;

/// Who answers. The host adds the key for the provider's own address only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Provider {
    OpenRouter,
    Venice,
    /// Any OpenAI-compatible server: `base_url` up to the version, such as `https://api.example.com/v1`.
    Custom { base_url: String },
}

impl Provider {
    /// The address of the chat completions. A custom address must be https, or plain http on this phone or a private
    /// network (a server of one's own).
    pub fn endpoint(&self) -> Result<String> {
        match self {
            Provider::OpenRouter => Ok(format!("{OPENROUTER}/chat/completions")),
            Provider::Venice => Ok(format!("{}/chat/completions", iris_cloud::API)),
            Provider::Custom { base_url } => {
                let url = url::Url::parse(base_url.trim()).map_err(|_| Error::Provider)?;
                let host = url.host_str().ok_or(Error::Provider)?;
                let local = host == "localhost" || match host.parse::<std::net::Ipv4Addr>() {
                    Ok(ip) => ip.is_loopback() || ip.is_private(),
                    Err(_) => false,
                };
                let ok = match url.scheme() {
                    "https" => true,
                    "http" => local,
                    _ => false,
                };
                if !ok || !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
                    return Err(Error::Provider);
                }
                Ok(format!("{}/chat/completions", url.as_str().trim_end_matches('/')))
            }
        }
    }

    fn check_model(&self, model: &str) -> Result<()> {
        match self {
            // end-to-end encrypted models only take encrypted requests, without tools
            Provider::Venice => validate_plain_model_id(model).map_err(|_| Error::Model),
            _ => {
                let ok = !model.is_empty() && model.len() <= 200 && model.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-/:@".contains(&c));
                if ok {
                    Ok(())
                } else {
                    Err(Error::Model)
                }
            }
        }
    }
}

/// Most tokens of one answer, when the app does not say.
const ANSWER_TOKENS: u32 = 2048;
/// The same with the thoughts before it (Venice: `max_completion_tokens` counts them).
const THOUGHTS_AND_ANSWER_TOKENS: u32 = 4096;

/// Settings of a request.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// OpenRouter: only route to providers that do not keep or train on prompts.
    pub deny_data_collection: bool,
    /// Venice: how much the model thinks before it answers ([`crate::model::level`]). The others are told nothing.
    pub reasoning: Reasoning,
    /// The model thinks before it answers. Its thoughts count against the limit, so it gets more room.
    pub thinks: bool,
    /// Most tokens of one answer, thoughts included; 0 for the default.
    pub max_tokens: u32,
}

/// One message of the conversation, in the wire format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Message {
    System {
        content: String,
    },
    User {
        content: String,
    },
    Assistant {
        content: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tool_calls: Vec<ToolCall>,
    },
    Tool {
        tool_call_id: String,
        content: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: FunctionCall,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionCall {
    pub name: String,
    /// The arguments as the model wrote them: a JSON object as text.
    pub arguments: String,
}

/// What the model answered: text, tool calls, or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub text: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    /// The model stopped at the token limit.
    pub truncated: bool,
    /// What it took, when the provider says so.
    pub usage: Option<Usage>,
}

/// The JSON body of one chat completion with `tools` on offer (`tool_choice: auto`).
pub fn request_body(provider: &Provider, model: &str, messages: &[Message], tools: &[Tool], options: &Options) -> Result<Vec<u8>> {
    body(provider, model, messages, tools, options, false)
}

fn body(provider: &Provider, model: &str, messages: &[Message], tools: &[Tool], options: &Options, stream: bool) -> Result<Vec<u8>> {
    provider.check_model(model)?;
    let messages = serde_json::to_value(messages).map_err(|_| Error::Protocol)?;
    if messages.to_string().len() > MAX_REQUEST_BYTES {
        return Err(Error::Limit);
    }
    let max_tokens = match options.max_tokens {
        0 if options.thinks => THOUGHTS_AND_ANSWER_TOKENS,
        0 => ANSWER_TOKENS,
        set => set,
    };
    let mut body = json!({"model": model, "messages": messages, "stream": stream, "temperature": 0.3});
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.iter().map(Tool::function).collect());
        body["tool_choice"] = json!("auto");
    }
    match provider {
        Provider::Venice => {
            body["max_completion_tokens"] = json!(max_tokens);
            // documented by Venice: the last event of a stream carries the tokens used
            if stream {
                body["stream_options"] = json!({"include_usage": true});
            }
            let mut venice = json!({"include_venice_system_prompt": false, "enable_web_search": "off"});
            match &options.reasoning {
                Reasoning::Default => {}
                Reasoning::Off => {
                    body["reasoning"] = json!({"enabled": false});
                    venice["disable_thinking"] = json!(true);
                    venice["strip_thinking_response"] = json!(true);
                }
                Reasoning::Effort(level) => body["reasoning"] = json!({"effort": level}),
            }
            body["venice_parameters"] = venice;
        }
        Provider::OpenRouter => {
            body["max_tokens"] = json!(max_tokens);
            // OpenRouter's documented routing preference; "allow" is its default and is not sent
            if options.deny_data_collection {
                body["provider"] = json!({"data_collection": "deny"});
            }
        }
        Provider::Custom { .. } => body["max_tokens"] = json!(max_tokens),
    }
    serde_json::to_vec(&body).map_err(|_| Error::Protocol)
}

/// The error a status code (or an `error.code` in the body) stands for.
pub fn status_error(status: u16) -> Error {
    match status {
        401 => Error::Authentication,
        402 => Error::Credits,
        403 => Error::Authentication,
        404 | 502 | 503 => Error::Model,
        408 | 504 => Error::Network,
        413 => Error::Limit,
        429 => Error::RateLimit,
        499 => Error::Cancelled,
        _ => Error::Protocol,
    }
}

/// The model's answer from a successful response body.
pub fn parse_reply(body: &[u8]) -> Result<Reply> {
    parse_value(&serde_json::from_slice(body).map_err(|_| Error::Protocol)?)
}

/// The model's answer from a response in the shape of a chat completion (also what [`crate::stream`] puts together).
pub fn parse_value(value: &Value) -> Result<Reply> {
    // some providers answer 200 with an error object instead of choices
    if value.get("choices").is_none() {
        let code = value.pointer("/error/code").and_then(Value::as_u64).unwrap_or(0);
        return Err(if code > 0 { status_error(code as u16) } else { Error::Protocol });
    }
    let choice = value.pointer("/choices/0").ok_or(Error::Protocol)?;
    let message = choice.get("message").ok_or(Error::Protocol)?;
    let text = message.get("content").and_then(Value::as_str).map(strip_thinking).filter(|t| !t.is_empty());
    if text.as_ref().is_some_and(|t| t.len() > MAX_REPLY_BYTES) {
        return Err(Error::Limit);
    }
    let mut tool_calls = Vec::new();
    if let Some(calls) = message.get("tool_calls").filter(|v| !v.is_null()) {
        let calls = calls.as_array().ok_or(Error::Protocol)?;
        if calls.len() > MAX_REPLY_CALLS {
            return Err(Error::Limit);
        }
        for (call, id) in calls.iter().zip(call_ids(calls)) {
            let function = call.get("function").ok_or(Error::Protocol)?;
            let name = function.get("name").and_then(Value::as_str).ok_or(Error::Protocol)?;
            // the arguments are a JSON object written as text; a few servers send the object itself
            let arguments = match function.get("arguments") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Object(o)) => Value::Object(o.clone()).to_string(),
                None | Some(Value::Null) => String::new(),
                Some(_) => return Err(Error::Protocol),
            };
            tool_calls.push(ToolCall { id, kind: "function".into(), function: FunctionCall { name: name.chars().take(64).collect(), arguments } });
        }
    }
    if text.is_none() && tool_calls.is_empty() {
        return Err(Error::Protocol);
    }
    let truncated = choice.get("finish_reason").and_then(Value::as_str) == Some("length");
    Ok(Reply { text, tool_calls, truncated, usage: Usage::of(value) })
}

/// One id per call, each different: a result names its call by the id alone. The first call with an id keeps it; one
/// without a usable id, or with the id of an earlier call, gets `call_<n>` with a number no other call uses.
fn call_ids(calls: &[Value]) -> Vec<String> {
    let given: Vec<Option<&str>> = calls.iter().map(|c| c.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 200)).collect();
    let mut taken: HashSet<String> = given.iter().flatten().map(|s| s.to_string()).collect();
    let mut kept = HashSet::new();
    let mut ids = Vec::with_capacity(calls.len());
    for (i, id) in given.into_iter().enumerate() {
        ids.push(match id.filter(|id| kept.insert(*id)) {
            Some(id) => id.to_string(),
            None => {
                let new = (i..).map(|n| format!("call_{n}")).find(|c| !taken.contains(c)).expect("some number is free");
                taken.insert(new.clone());
                new
            }
        });
    }
    ids
}

/// Like [`complete`], streamed: `on_text` gets the answer text so far while the model writes it. The first answer of a
/// model on a server of the user's own comes whole, until it is known that it does not begin inside a thought (`thinking.rs`).
pub fn complete_streaming(transport: &dyn Transport, provider: &Provider, model: &str, messages: &[Message], tools: &[Tool], options: &Options, on_text: TextSink) -> Result<Reply> {
    let body = body(provider, model, messages, tools, options, true)?;
    let after_tools = matches!(messages.last(), Some(Message::Tool { .. }));
    let assembler = Arc::new(Mutex::new(Some(Assembler::holding(on_text, thinking::may_begin_in_a_thought(provider, model, after_tools)))));
    let feed = assembler.clone();
    let response = transport.stream(
        HttpRequest {
            method: "POST".into(),
            url: provider.endpoint()?,
            headers: BTreeMap::from([("Content-Type".into(), "application/json".into()), ("Accept".into(), "text/event-stream".into())]),
            body,
        },
        Arc::new(move |bytes: &[u8]| feed.lock().unwrap().as_mut().is_some_and(|a| a.feed(bytes))),
    );
    // taken out, so a host that hands over bytes after the end, or after a failure, changes nothing
    let assembler = assembler.lock().unwrap().take().ok_or(Error::Protocol)?;
    let response = response?;
    let Streamed { reply, text, finished, held } = assembler.finish_streamed(response.status)?;
    // cut off before its thought ended: no answer, just like one whose thought was marked
    if held && !finished && reply.tool_calls.is_empty() && thinking::began_in_a_thought(provider, model, after_tools) {
        return Err(Error::Protocol);
    }
    thinking::learn(provider, model, after_tools, &text, finished);
    Ok(reply)
}

/// Sends one chat completion through the host and reads the answer.
pub fn complete(transport: &dyn Transport, provider: &Provider, model: &str, messages: &[Message], tools: &[Tool], options: &Options) -> Result<Reply> {
    let body = request_body(provider, model, messages, tools, options)?;
    let response = transport.execute(HttpRequest {
        method: "POST".into(),
        url: provider.endpoint()?,
        headers: BTreeMap::from([("Content-Type".into(), "application/json".into()), ("Accept".into(), "application/json".into())]),
        body,
    })?;
    if response.body.len() > iris_cloud::MAX_HTTP_BYTES {
        return Err(Error::Limit);
    }
    match response.status {
        200..=299 => parse_reply(&response.body),
        status => Err(status_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iris_core::actions::registry;

    fn tools() -> Vec<Tool> {
        let actions: Vec<_> = ["timer.set", "list.add"].iter().map(|id| registry().get(id).unwrap()).collect();
        iris_core::tool::tools(&actions, "de")
    }

    fn body(provider: &Provider, options: &Options) -> Value {
        let messages = [Message::System { content: "s".into() }, Message::User { content: "u".into() }];
        serde_json::from_slice(&request_body(provider, "some/model", &messages, &tools(), options).unwrap()).unwrap()
    }

    #[test]
    fn the_request_offers_the_tools_natively() {
        let b = body(&Provider::OpenRouter, &Options { deny_data_collection: true, ..Default::default() });
        assert_eq!(b["tool_choice"], "auto");
        assert_eq!(b["tools"][0]["type"], "function");
        assert_eq!(b["tools"][0]["function"]["name"], "timer_set");
        assert_eq!(b["tools"][1]["function"]["parameters"]["required"], json!(["items"]));
        assert_eq!(b["provider"]["data_collection"], "deny");
        assert_eq!(b["messages"][0], json!({"role": "system", "content": "s"}));
        assert_eq!(b["stream"], false);
        let plain = body(&Provider::OpenRouter, &Options::default());
        assert!(plain.get("provider").is_none());
    }

    #[test]
    fn venice_gets_its_parameters_and_never_an_end_to_end_encrypted_model() {
        let messages = [Message::User { content: "u".into() }];
        let b: Value = serde_json::from_slice(&request_body(&Provider::Venice, "venice-uncensored", &messages, &tools(), &Options { reasoning: Reasoning::Off, ..Default::default() }).unwrap()).unwrap();
        assert_eq!(b["venice_parameters"]["include_venice_system_prompt"], false);
        assert_eq!(b["venice_parameters"]["enable_web_search"], "off");
        assert_eq!(b["reasoning"]["enabled"], false);
        assert!(b.get("max_completion_tokens").is_some());
        assert_eq!(request_body(&Provider::Venice, "e2ee-some-model", &messages, &tools(), &Options::default()), Err(Error::Model));
        assert!(b.get("stream_options").is_none(), "only a stream has stream options");
        let streamed: Value = serde_json::from_slice(&super::body(&Provider::Venice, "venice-uncensored", &messages, &tools(), &Options::default(), true).unwrap()).unwrap();
        assert_eq!(streamed["stream_options"], json!({"include_usage": true}));
        let other: Value = serde_json::from_slice(&super::body(&Provider::OpenRouter, "some/model", &messages, &tools(), &Options::default(), true).unwrap()).unwrap();
        assert!(other.get("stream_options").is_none());
    }

    #[test]
    fn each_level_is_sent_as_venice_documents_it() {
        use crate::model::{level, ModelRef, Thinking};
        use crate::router::Difficulty::{Hard, Normal};
        // what a request says about thinking: `reasoning`, and whether Venice's own switch is set
        let sent = |thinks: bool, levels: &[&str], setting: &str, difficulty| {
            let model = ModelRef { provider: Provider::Venice, model: "some-model".into(), thinks, levels: levels.iter().map(|l| l.to_string()).collect() };
            let reasoning = level(&model, &Thinking::parse(setting).unwrap(), difficulty).reasoning;
            let messages = [Message::User { content: "u".into() }];
            let b: Value = serde_json::from_slice(&request_body(&model.provider, &model.model, &messages, &[], &Options { reasoning, ..Default::default() }).unwrap()).unwrap();
            let switch = |name: &str| b["venice_parameters"].get(name).cloned();
            assert_eq!(switch("disable_thinking"), switch("strip_thinking_response"));
            (b.get("reasoning").cloned(), switch("disable_thinking"))
        };
        let off = (Some(json!({"enabled": false})), Some(json!(true)));
        let nothing = (None, None);
        let effort = |l: &str| (Some(json!({"effort": l})), None);
        let levels = ["high", "low", "none"];
        assert_eq!(sent(true, &levels, "off", Hard), off);
        assert_eq!(sent(true, &levels, "on", Normal), nothing);
        assert_eq!(sent(true, &levels, "auto", Normal), off);
        assert_eq!(sent(true, &levels, "auto", Hard), effort("low"));
        for l in levels {
            assert_eq!(sent(true, &levels, l, Normal), effort(l));
        }
        assert_eq!(sent(true, &levels, "medium", Hard), off, "a level the model does not have never goes out");
        // only on and off
        assert_eq!(sent(true, &[], "auto", Normal), off);
        assert_eq!(sent(true, &[], "auto", Hard), nothing);
        // a model that cannot think
        for setting in ["off", "on", "auto", "low"] {
            assert_eq!(sent(false, &[], setting, Hard), nothing, "{setting}");
        }
    }

    #[test]
    fn a_custom_address_must_be_https_or_local() {
        let custom = |u: &str| Provider::Custom { base_url: u.into() }.endpoint();
        assert_eq!(custom("https://api.example.com/v1/").unwrap(), "https://api.example.com/v1/chat/completions");
        assert_eq!(custom("http://192.168.1.20:8080/v1").unwrap(), "http://192.168.1.20:8080/v1/chat/completions");
        assert!(custom("http://localhost:11434/v1").is_ok());
        assert_eq!(custom("http://api.example.com/v1"), Err(Error::Provider));
        assert_eq!(custom("ftp://example.com"), Err(Error::Provider));
        assert_eq!(custom("https://user:pw@example.com/v1"), Err(Error::Provider));
        assert_eq!(custom("https://example.com/v1?key=x"), Err(Error::Provider));
        assert_eq!(custom("not a url"), Err(Error::Provider));
    }

    #[test]
    fn a_model_id_with_odd_characters_is_refused() {
        let messages = [Message::User { content: "u".into() }];
        assert_eq!(request_body(&Provider::OpenRouter, "", &messages, &[], &Options::default()), Err(Error::Model));
        assert_eq!(request_body(&Provider::OpenRouter, "a model", &messages, &[], &Options::default()), Err(Error::Model));
        assert!(request_body(&Provider::OpenRouter, "vendor/model-1.5:free", &messages, &[], &Options::default()).is_ok());
    }

    #[test]
    fn the_history_goes_out_in_the_wire_format() {
        let call = ToolCall { id: "c1".into(), kind: "function".into(), function: FunctionCall { name: "timer_set".into(), arguments: r#"{"seconds":600}"#.into() } };
        let messages = vec![Message::Assistant { content: None, tool_calls: vec![call] }, Message::Tool { tool_call_id: "c1".into(), content: r#"{"ok":true}"#.into() }];
        let v = serde_json::to_value(&messages).unwrap();
        assert_eq!(v[0]["role"], "assistant");
        assert!(v[0]["content"].is_null());
        assert_eq!(v[0]["tool_calls"][0]["function"]["name"], "timer_set");
        assert_eq!(v[1], json!({"role": "tool", "tool_call_id": "c1", "content": r#"{"ok":true}"#}));
    }

    #[test]
    fn a_reply_with_tool_calls_is_read() {
        let body = json!({"choices": [{"finish_reason": "tool_calls", "message": {"role": "assistant", "content": null, "tool_calls": [
            {"id": "a", "type": "function", "function": {"name": "list_add", "arguments": "{\"list\":\"Einkauf\",\"items\":[{\"title\":\"Milch\"}]}"}},
            {"type": "function", "function": {"name": "timer_set", "arguments": {"seconds": 60}}}
        ]}}]});
        let r = parse_reply(body.to_string().as_bytes()).unwrap();
        assert_eq!(r.text, None);
        assert_eq!(r.tool_calls.len(), 2);
        assert_eq!(r.tool_calls[0].id, "a");
        assert_eq!(r.tool_calls[1].id, "call_1");
        assert_eq!(r.tool_calls[1].function.arguments, r#"{"seconds":60}"#);
    }

    #[test]
    fn every_call_of_a_reply_gets_an_id_of_its_own() {
        let ids = |given: &[Value]| -> Vec<String> {
            let calls: Vec<Value> = given.iter().map(|id| json!({"id": id, "function": {"name": "clock_time", "arguments": "{}"}})).collect();
            let r = parse_reply(json!({"choices": [{"message": {"tool_calls": calls}}]}).to_string().as_bytes()).unwrap();
            r.tool_calls.into_iter().map(|c| c.id).collect()
        };
        assert_eq!(ids(&[json!("a"), json!("a"), json!("b")]), ["a", "call_1", "b"]);
        assert_eq!(ids(&[json!(""), json!(null), json!("x".repeat(201))]), ["call_0", "call_1", "call_2"]);
        // a new id never takes one that another call brought, before or after it
        assert_eq!(ids(&[json!("call_1"), json!(""), json!("call_2"), json!("call_1")]), ["call_1", "call_3", "call_2", "call_4"]);
    }

    #[test]
    fn a_text_reply_loses_its_thinking() {
        let body = json!({"choices": [{"finish_reason": "length", "message": {"content": "<think>hm</think> Erledigt."}}]});
        let r = parse_reply(body.to_string().as_bytes()).unwrap();
        assert_eq!(r.text.as_deref(), Some("Erledigt."));
        assert!(r.truncated && r.tool_calls.is_empty());
    }

    #[test]
    fn errors_and_empty_replies_are_errors() {
        assert_eq!(parse_reply(br#"{"error":{"code":402,"message":"x"}}"#), Err(Error::Credits));
        assert_eq!(parse_reply(br#"{"error":{"message":"x"}}"#), Err(Error::Protocol));
        assert_eq!(parse_reply(br#"{"choices":[{"message":{"content":"  "}}]}"#), Err(Error::Protocol));
        assert_eq!(parse_reply(b"not json"), Err(Error::Protocol));
        let many = |n: usize| -> Vec<Value> { (0..n).map(|i| json!({"id": format!("c{i}"), "function": {"name": "clock_time", "arguments": "{}"}})).collect() };
        let read = |n: usize| parse_reply(json!({"choices": [{"message": {"tool_calls": many(n)}}]}).to_string().as_bytes());
        assert_eq!(read(MAX_REPLY_CALLS).unwrap().tool_calls.len(), MAX_REPLY_CALLS, "the loop decides how many of them run");
        assert_eq!(read(MAX_REPLY_CALLS + 1), Err(Error::Limit));
        assert_eq!(status_error(401), Error::Authentication);
        assert_eq!(status_error(429), Error::RateLimit);
        assert_eq!(status_error(404), Error::Model);
    }
}
