//! The `say` tool: a sentence for the user in the middle of the work. The core handles it itself, as it does
//! `load_module`. Models differ: some write such a sentence beside their tool calls, which counts the same.

use iris_cloud::plain::strip_thinking;
use iris_core::tool::{Risk, Tool};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The function name of the tool.
pub(crate) const SAY: &str = "say";
/// Longest sentence, in characters.
const MAX_CHARS: usize = 300;
/// Most sentences between the user's words and the answer, from both ways together.
pub(crate) const MAX_INTERIMS: usize = 4;

const DE: &str = include_str!("../../../lang/agent/de.toml");
const EN: &str = include_str!("../../../lang/agent/en.toml");

#[derive(Deserialize)]
struct Words {
    say: String,
}

fn words(lang: &str) -> &'static Words {
    static WORDS: OnceLock<HashMap<&'static str, Words>> = OnceLock::new();
    let all = WORDS.get_or_init(|| HashMap::from([("de", toml::from_str(DE).expect("lang/agent/de.toml is valid")), ("en", toml::from_str(EN).expect("lang/agent/en.toml is valid"))]));
    all.get(lang).unwrap_or_else(|| &all["en"])
}

pub(crate) fn tool(lang: &str) -> Tool {
    Tool {
        name: SAY.into(),
        id: SAY.into(),
        description: words(lang).say.clone(),
        parameters: json!({
            "type": "object",
            "properties": {"text": {"type": "string", "maxLength": MAX_CHARS}},
            "required": ["text"],
            "additionalProperties": false,
        }),
        risk: Risk::Read,
        confirm: false,
    }
}

/// The sentence of a call, without what the model thought in it, or the code of what is wrong with it.
pub(crate) fn sentence(arguments: &str) -> Result<String, &'static str> {
    #[derive(Deserialize)]
    struct Args {
        text: String,
    }
    let Args { text } = serde_json::from_str(arguments).map_err(|_| "malformed")?;
    let text = strip_thinking(&text);
    match text.chars().count() {
        0 => Err("missing_field"),
        n if n > MAX_CHARS => Err("too_large"),
        _ => Ok(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_text_of_a_length_one_can_listen_to() {
        assert_eq!(sentence(r#"{"text": " Ich sehe nach. "}"#), Ok("Ich sehe nach.".into()));
        assert_eq!(sentence(&json!({"text": "ä".repeat(300)}).to_string()), Ok("ä".repeat(300)));
        assert_eq!(sentence(&json!({"text": "ä".repeat(301)}).to_string()), Err("too_large"));
        assert_eq!(sentence(r#"{"text": " "}"#), Err("missing_field"));
        assert_eq!(sentence(r#"{"text": "<think>geheim</think>Ich sehe nach."}"#), Ok("Ich sehe nach.".into()));
        assert_eq!(sentence(r#"{"text": "geheim</think> Ich sehe nach."}"#), Ok("Ich sehe nach.".into()));
        assert_eq!(sentence(r#"{"text": "<think>geheim ohne Ende"}"#), Err("missing_field"));
        assert_eq!(sentence(r#"{"say": "Hallo"}"#), Err("malformed"));
        assert_eq!(sentence("Hallo"), Err("malformed"));
    }
}
