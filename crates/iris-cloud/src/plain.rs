//! Venice models without end-to-end encryption ("private" and "anonymized" models).
//!
//! The request goes over TLS to Venice as ordinary text: Venice (and for anonymized models the
//! upstream provider) can read it. That is the user's explicit choice in the settings; this module
//! never sends an E2EE model's request in plaintext, so an E2EE choice is never silently downgraded.
//! The same host transport, key handling and cancellation as the encrypted path are used.

use crate::{Error, HttpRequest, Result, Transport, API, MAX_HTTP_BYTES, MAX_REPLY_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// How Venice handles a model's requests, as its catalog states it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Privacy {
    /// Encrypted on the phone, decrypted only in the attested enclave.
    E2ee,
    /// Plaintext to Venice's own servers, which Venice says keep no prompts.
    Private,
    /// Plaintext, forwarded by Venice to a third-party provider without the user's identity.
    Anonymized,
}

/// One text model of the live catalog.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    pub privacy: Privacy,
    pub context_tokens: u64,
    /// The model thinks before it answers; that can be switched off.
    pub reasoning: bool,
    /// The reasoning levels the model takes (`reasoning.effort`), as the catalog lists them; empty: no levels.
    pub effort_options: Vec<String>,
    /// The level the model uses when none is sent; empty when it has no levels.
    pub default_effort: String,
}

/// Every reasoning level Venice documents for `reasoning.effort`.
pub const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// How much the model thinks before it answers, chosen in the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reasoning {
    /// Nothing is sent: the model's own default.
    #[default]
    Default,
    /// Thinking switched off (Venice's own toggle, the fastest answers); thinking is also dropped from the reply.
    Off,
    /// One of [EFFORTS], sent as `reasoning.effort`.
    Effort(String),
}
impl Reasoning {
    /// "" (default), "off", or a level of [EFFORTS]; anything else is refused.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "" => Ok(Self::Default),
            "off" => Ok(Self::Off),
            v if EFFORTS.contains(&v) => Ok(Self::Effort(v.into())),
            _ => Err(Error::Protocol),
        }
    }
}

/// Options of a plaintext request, chosen in the settings.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub reasoning: Reasoning,
}

pub const MAX_PROMPT_BYTES: usize = 64 * 1024;

/// A model id as Venice writes them. E2EE models ("e2ee-...") are refused: they only take encrypted requests.
pub fn validate_plain_model_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.starts_with("e2ee-")
        || id.len() > 200
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(Error::Model);
    }
    Ok(())
}

/// Every online text model, E2EE ones first, then private, then anonymized, each by name.
pub fn parse_catalog(value: &Value) -> Result<Vec<CatalogModel>> {
    let data = value.get("data").and_then(Value::as_array).ok_or(Error::Protocol)?;
    if data.len() > 5000 {
        return Err(Error::Limit);
    }
    let mut out: Vec<CatalogModel> = data
        .iter()
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?;
            if m.get("type").and_then(Value::as_str).is_some_and(|t| t != "text") {
                return None;
            }
            let spec = m.get("model_spec")?;
            if spec.get("offline").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let caps = spec.get("capabilities");
            let flag = |name: &str| caps.and_then(|c| c.get(name)).and_then(Value::as_bool) == Some(true);
            let privacy = if flag("supportsE2EE") && flag("supportsTeeAttestation") {
                // the same rule the encrypted path uses: the catalog, never the name, decides
                if crate::validate_model_id(id).is_err() {
                    return None;
                }
                Privacy::E2ee
            } else {
                // a model that only takes encrypted requests is never offered for plaintext
                if validate_plain_model_id(id).is_err() || flag("supportsE2EE") {
                    return None;
                }
                match spec.get("privacy").and_then(Value::as_str) {
                    Some("private") => Privacy::Private,
                    Some("anonymized") => Privacy::Anonymized,
                    _ => return None, // unknown handling: not offered
                }
            };
            Some(CatalogModel {
                id: id.into(),
                name: spec.get("name").and_then(Value::as_str).unwrap_or(id).chars().take(160).collect(),
                privacy,
                context_tokens: spec.get("availableContextTokens").and_then(Value::as_u64).unwrap_or(0),
                reasoning: flag("supportsReasoning"),
                effort_options: if flag("supportsReasoningEffort") {
                    caps.and_then(|c| c.get("reasoningEffortOptions")).and_then(Value::as_array).map(|a| {
                        a.iter().filter_map(Value::as_str).filter(|e| EFFORTS.contains(e)).map(String::from).collect()
                    }).unwrap_or_default()
                } else {
                    vec![]
                },
                default_effort: caps.and_then(|c| c.get("defaultReasoningEffort")).and_then(Value::as_str)
                    .filter(|e| EFFORTS.contains(e) && flag("supportsReasoningEffort")).unwrap_or_default().into(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.privacy.cmp(&b.privacy).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// The JSON body of a plaintext chat completion. `history` is a JSON array of `{"role","content"}`
/// (roles user, assistant, system; anything else is dropped).
pub fn request_body(model: &str, system: &str, history: &str, user: &str, options: Options) -> Result<Vec<u8>> {
    validate_plain_model_id(model)?;
    if system.len() + history.len() + user.len() > MAX_PROMPT_BYTES {
        return Err(Error::Limit);
    }
    let mut messages = vec![json!({"role":"system","content":system})];
    if !history.trim().is_empty() {
        let past: Vec<Value> = serde_json::from_str(history).map_err(|_| Error::Protocol)?;
        for m in past.iter().rev().take(9).rev() {
            let role = m.get("role").and_then(Value::as_str).unwrap_or_default();
            let content = m.get("content").and_then(Value::as_str).unwrap_or_default();
            if matches!(role, "user" | "assistant" | "system") && !content.is_empty() {
                messages.push(json!({"role":role,"content":content}));
            }
        }
    }
    messages.push(json!({"role":"user","content":user}));
    let mut venice = json!({"include_venice_system_prompt":false,"enable_web_search":"off"});
    let off = options.reasoning == Reasoning::Off;
    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": false,
        "temperature": 0.4,
        // thoughts count against the limit: a thinking model needs room for them before the answer
        "max_completion_tokens": if off { 1024 } else { 4096 },
    });
    match &options.reasoning {
        Reasoning::Default => {}
        // Venice's own toggle (recommended in its guide) plus the older parameter for models that only know that one
        Reasoning::Off => {
            body["reasoning"] = json!({"enabled": false});
            venice["disable_thinking"] = json!(true);
            venice["strip_thinking_response"] = json!(true);
        }
        Reasoning::Effort(level) => body["reasoning"] = json!({"effort": level}),
    }
    body["venice_parameters"] = venice;
    serde_json::to_vec(&body).map_err(|_| Error::Protocol)
}

/// The reply text and whether it stopped at the token limit. Thinking is never part of the answer.
pub fn parse_reply(body: &[u8]) -> Result<(String, bool, String)> {
    let value: Value = serde_json::from_slice(body).map_err(|_| Error::Protocol)?;
    let choice = value.pointer("/choices/0").ok_or(Error::Protocol)?;
    let content = choice.pointer("/message/content").and_then(Value::as_str).unwrap_or_default();
    let text = strip_thinking(content);
    if text.is_empty() {
        return Err(Error::Protocol);
    }
    if text.len() > MAX_REPLY_BYTES {
        return Err(Error::Limit);
    }
    let truncated = choice.get("finish_reason").and_then(Value::as_str) == Some("length");
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default().chars().take(200).collect();
    Ok((text, truncated, id))
}

/// Removes `<think>...</think>` blocks (also one left open at the end) and trims the rest.
pub fn strip_thinking(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        match rest.find("<think>") {
            Some(start) => {
                out.push_str(&rest[..start]);
                match rest[start..].find("</think>") {
                    Some(end) => rest = &rest[start + end + "</think>".len()..],
                    None => break,
                }
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    // a reply that starts inside a thought whose opening tag was cut off by the provider
    let out = match out.find("</think>") {
        Some(end) => out[end + "</think>".len()..].to_string(),
        None => out,
    };
    out.trim().to_string()
}

pub(crate) fn send(transport: &dyn Transport, body: Vec<u8>) -> Result<Vec<u8>> {
    let response = transport.execute(HttpRequest {
        method: "POST".into(),
        url: format!("{API}/chat/completions"),
        headers: BTreeMap::from([
            ("Content-Type".into(), "application/json".into()),
            ("Accept".into(), "application/json".into()),
        ]),
        body,
    })?;
    if response.body.len() > MAX_HTTP_BYTES {
        return Err(Error::Limit);
    }
    match response.status {
        200..=299 => Ok(response.body),
        404 => Err(Error::Model),
        400 | 422 => Err(Error::Protocol),
        401 | 403 => Err(Error::Authentication),
        402 => Err(Error::Credits),
        429 => Err(Error::RateLimit),
        _ => Err(Error::Network),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lists_every_online_text_model_by_privacy() {
        let data = json!({"data":[
            {"id":"qwen-4-35b-a3b","type":"text","model_spec":{"name":"Qwen 4 35B A3B","privacy":"private","availableContextTokens":500000,
                "capabilities":{"supportsE2EE":false,"supportsTeeAttestation":false,"supportsReasoning":true}}},
            {"id":"claude-opus-5-5","type":"text","model_spec":{"name":"Claude Opus 5.5","privacy":"anonymized","capabilities":{"supportsReasoning":true,
                "supportsReasoningEffort":true,"reasoningEffortOptions":["low","high","turbo","max"],"defaultReasoningEffort":"high"}}},
            {"id":"e2ee-glm-5-3-p","type":"text","model_spec":{"name":"GLM 5.3","privacy":"private",
                "capabilities":{"supportsE2EE":true,"supportsTeeAttestation":true}}},
            {"id":"old-model","type":"text","model_spec":{"name":"Old","privacy":"private","offline":true}},
            {"id":"strange","type":"text","model_spec":{"name":"Strange","privacy":"unknown"}},
            {"id":"e2ee-half","type":"text","model_spec":{"name":"Half","privacy":"private","capabilities":{"supportsE2EE":true}}},
            {"id":"flux","type":"image","model_spec":{"name":"Flux","privacy":"private"}}
        ]});
        let models = parse_catalog(&data).unwrap();
        let ids: Vec<_> = models.iter().map(|m| (m.id.as_str(), m.privacy)).collect();
        assert_eq!(ids, vec![
            ("e2ee-glm-5-3-p", Privacy::E2ee),
            ("qwen-4-35b-a3b", Privacy::Private),
            ("claude-opus-5-5", Privacy::Anonymized),
        ]);
        assert!(models[1].reasoning && models[1].context_tokens == 500_000);
        assert!(models[1].effort_options.is_empty() && models[1].default_effort.is_empty());
        assert_eq!(serde_json::to_value(&models[0]).unwrap()["privacy"], "e2ee");
        // unknown levels are dropped, the default is kept
        assert_eq!(models[2].effort_options, vec!["low", "high", "max"]);
        assert_eq!(models[2].default_effort, "high");
    }

    #[test]
    fn e2ee_models_are_never_sent_as_plaintext() {
        assert_eq!(request_body("e2ee-glm-5-3-p", "s", "[]", "u", Options::default()).err(), Some(Error::Model));
        assert_eq!(request_body("bad id", "s", "[]", "u", Options::default()).err(), Some(Error::Model));
        assert!(request_body("qwen-4-35b-a3b", "s", "[]", "u", Options::default()).is_ok());
    }

    #[test]
    fn reasoning_choice_is_sent_as_venice_documents_it() {
        let body = |r: &str| -> Value {
            serde_json::from_slice(&request_body("m", "s", "", "u", Options { reasoning: Reasoning::parse(r).unwrap() }).unwrap()).unwrap()
        };
        assert!(body("").get("reasoning").is_none());
        assert!(body("")["venice_parameters"].get("disable_thinking").is_none());
        assert_eq!(body("high")["reasoning"], json!({"effort":"high"}));
        assert_eq!(body("none")["reasoning"], json!({"effort":"none"}));
        assert_eq!(body("off")["reasoning"], json!({"enabled":false}));
        assert_eq!(body("max")["max_completion_tokens"], 4096);
        assert!(Reasoning::parse("turbo").is_err() && Reasoning::parse("HIGH").is_err());
    }

    #[test]
    fn fast_requests_switch_thinking_off_and_keep_the_venice_prompt_out() {
        let history = r#"[{"role":"system","content":"memory"},{"role":"user","content":"hi"},{"role":"assistant","content":"hello"},{"role":"tool","content":"x"}]"#;
        let body: Value = serde_json::from_slice(&request_body("qwen-4-35b-a3b", "rules", history, "now", Options { reasoning: Reasoning::Off }).unwrap()).unwrap();
        let roles: Vec<_> = body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, vec!["system", "system", "user", "assistant", "user"]);
        assert_eq!(body["venice_parameters"]["disable_thinking"], true);
        assert_eq!(body["venice_parameters"]["strip_thinking_response"], true);
        assert_eq!(body["reasoning"]["enabled"], false);
        assert_eq!(body["max_completion_tokens"], 1024);
        assert_eq!(body["venice_parameters"]["include_venice_system_prompt"], false);
        assert_eq!(body["venice_parameters"]["enable_web_search"], "off");
        assert_eq!(body["stream"], false);
        let slow: Value = serde_json::from_slice(&request_body("qwen-4-35b-a3b", "rules", "", "now", Options::default()).unwrap()).unwrap();
        assert!(slow["venice_parameters"].get("disable_thinking").is_none());
        assert_eq!(slow["max_completion_tokens"], 4096);
        assert!(request_body("qwen-4-35b-a3b", &"x".repeat(MAX_PROMPT_BYTES), "", "u", Options::default()).is_err());
    }

    #[test]
    fn replies_lose_their_thinking() {
        assert_eq!(strip_thinking("<think>hmm</think>\n\nAnswer."), "Answer.");
        assert_eq!(strip_thinking("a <think>x</think>b<think>y</think> c"), "a b c");
        assert_eq!(strip_thinking("cut off thought</think>Answer"), "Answer");
        assert_eq!(strip_thinking("Answer<think>never closed"), "Answer");
        let body = br#"{"id":"chatcmpl-1","choices":[{"message":{"role":"assistant","content":"<think>t</think>Hi"},"finish_reason":"length"}]}"#;
        assert_eq!(parse_reply(body).unwrap(), ("Hi".to_string(), true, "chatcmpl-1".to_string()));
        assert_eq!(parse_reply(br#"{"choices":[{"message":{"content":"<think>only</think>"}}]}"#).err(), Some(Error::Protocol));
        assert_eq!(parse_reply(b"not json").err(), Some(Error::Protocol));
    }
}
