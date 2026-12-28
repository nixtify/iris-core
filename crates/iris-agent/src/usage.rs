//! What the requests to the model took: the tokens and the price the provider names, and an estimate of which part of a
//! request they went to. A number the provider does not name is missing and never 0, and nothing is worked out here.

use crate::provider::Message;
use crate::tokens;
use iris_core::tool::Tool;
use serde::Serialize;
use serde_json::Value;
use std::ops::AddAssign;

/// The tokens and the price of one reply, as its provider names them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    /// How many of `input` came from the provider's cache.
    pub cached: Option<u64>,
    pub cost_usd: Option<f64>,
}

impl Usage {
    /// From a chat completion or an event of its stream. `None` unless it names the tokens in both directions.
    pub(crate) fn of(response: &Value) -> Option<Self> {
        let usage = response.get("usage")?;
        let count = |name: &str| usage.get(name).and_then(Value::as_u64);
        let cached = usage.pointer("/prompt_tokens_details/cached_tokens").and_then(Value::as_u64);
        Some(Self { input: count("prompt_tokens")?, output: count("completion_tokens")?, cached, cost_usd: cost(response) })
    }
}

/// Venice names the price beside `usage`, split into dollars and its own unit DIEM: with a part in DIEM the dollars alone
/// would be too little. OpenRouter names it in `usage`, in credits of one dollar each.
fn cost(response: &Value) -> Option<f64> {
    let usd = match response.get("cost").filter(|c| c.is_object()) {
        Some(cost) if cost.get("diem").and_then(Value::as_f64).unwrap_or(0.0) > 0.0 => None,
        Some(cost) => cost.get("usd").and_then(Value::as_f64),
        None => response.pointer("/usage/cost").and_then(Value::as_f64),
    };
    usd.filter(|usd| usd.is_finite() && *usd >= 0.0)
}

/// Estimated tokens ([`tokens::estimate`]) of the parts of the requests, added up over the rounds: what is sent again
/// with every round counts every time, as the provider counts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Parts {
    /// The persona pack's text with its dials.
    pub character: usize,
    /// The modules' guidance in the instruction.
    pub guidance: usize,
    pub memory: usize,
    pub history: usize,
    pub tools: usize,
    /// What the tools returned.
    pub results: usize,
    /// The rules, what the user said and the model's own calls.
    pub other: usize,
}

impl AddAssign for Parts {
    fn add_assign(&mut self, more: Self) {
        self.character += more.character;
        self.guidance += more.guidance;
        self.memory += more.memory;
        self.history += more.history;
        self.tools += more.tools;
        self.results += more.results;
        self.other += more.other;
    }
}

/// What stays the same in every request of a turn, once it is known.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fixed {
    pub character: usize,
    pub guidance: usize,
    pub memory: usize,
    /// How many of the messages after the instruction are earlier ones of the conversation.
    pub earlier: usize,
}

impl Fixed {
    fn parts(&self, messages: &[Message], tools: &[Tool]) -> Parts {
        let mut parts = Parts { character: self.character, guidance: self.guidance, memory: self.memory, ..Parts::default() };
        for (at, message) in messages.iter().enumerate() {
            let size = size(message);
            match message {
                Message::System { .. } => parts.other += size.saturating_sub(self.character + self.guidance + self.memory),
                Message::Tool { .. } => parts.results += size,
                _ if (1..=self.earlier).contains(&at) => parts.history += size,
                _ => parts.other += size,
            }
        }
        parts.tools = tools.iter().map(|t| tokens::estimate(&t.function().to_string())).sum();
        parts
    }
}

fn size(message: &Message) -> usize {
    match message {
        Message::System { content } | Message::User { content } | Message::Tool { content, .. } => tokens::estimate(content),
        Message::Assistant { content, tool_calls } => {
            let calls: usize = tool_calls.iter().map(|c| tokens::estimate(&c.function.name) + tokens::estimate(&c.function.arguments)).sum();
            content.as_deref().map_or(0, tokens::estimate) + calls
        }
    }
}

/// The requests of a turn since its last result: what came before a question to the user stands in the result that
/// asked it, and is not counted again after the answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Spent {
    /// How often the model was asked.
    pub rounds: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<u64>,
    /// Missing as soon as one of the counted rounds does not name it: a sum would be too low. So is the price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Rounds whose tokens nobody named, such as one that was broken off. They are in none of the sums above.
    pub unknown_rounds: usize,
    pub parts: Parts,
}

impl Spent {
    pub(crate) fn ask(&mut self, fixed: &Fixed, messages: &[Message], tools: &[Tool]) {
        self.rounds += 1;
        self.unknown_rounds += 1;
        self.parts += fixed.parts(messages, tools);
    }

    /// The round that was asked last has named what it took.
    pub(crate) fn told(&mut self, usage: Usage) {
        self.unknown_rounds -= 1;
        let first = self.input.is_none();
        self.input = Some(self.input.unwrap_or(0).saturating_add(usage.input));
        self.output = Some(self.output.unwrap_or(0).saturating_add(usage.output));
        self.cached = if first { usage.cached } else { self.cached.zip(usage.cached).map(|(a, b)| a.saturating_add(b)) };
        self.cost_usd = if first { usage.cost_usd } else { self.cost_usd.zip(usage.cost_usd).map(|(a, b)| a + b) };
    }
}
