//! A token count without a tokenizer, for budgets that must hold before a request is sent.
//!
//! The model's own tokenizer is not in the core, so a part of the prompt is counted as one token per three bytes of
//! UTF-8. For German and English text that is an upper bound of both tokenizers `scripts/count-tokens.py` uses
//! (o200k_base about 4 to 4.5 bytes per token, Qwen2.5 about 3.3 to 4.5; German words with many umlauts are the low end),
//! so a text the estimate lets through is never larger than its budget. personas/README.md has the measurements.

/// The estimated tokens of `text`: its UTF-8 bytes divided by three, rounded up.
pub fn estimate(text: &str) -> usize {
    text.len().div_ceil(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_bytes_are_one_token_and_a_rest_counts_whole() {
        assert_eq!(estimate(""), 0);
        assert_eq!(estimate("abc"), 1);
        assert_eq!(estimate("abcd"), 2);
        // umlauts are two bytes each: they cost more, as they do in the tokenizers
        assert_eq!(estimate("äöü"), 2);
    }
}
