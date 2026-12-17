---
name: fix-sentence
description: Fix a sentence Iris understood or answered wrongly (a report like "I said X and it did Y"). Spec first, then the fix.
---

1. Reproduce: `cargo run -p iris-cli -- --lang <de|en> "<sentence>"`. Use the spec directives (`@now`, `@item`, `@playing` …, documented at the top of `crates/iris-cli/src/lib.rs`) when the outcome depends on time or state.
2. Write the expected conversation as a case in the matching `specs/*.spec` file (or a new file). Run `cargo run -p iris-cli -- spec specs/<file>.spec` and confirm it fails for the reported reason.
3. Fix it where the knowledge lives:
   - words, patterns, word lists, messages: the skill's `data/<skill>/<lang>.toml` or `lang/<lang>.toml`
   - logic: the skill's Rust code, without adding words of any language to Rust
   - free wording the network routes wrongly: add training templates to the skill and say that the brain needs a retrain; do not paper over it with a pattern that catches unrelated sentences
4. Run the whole suite (skill `verify`). Other specs must still hold: a fix that breaks an older sentence is not a fix.
5. In the PR, quote the original sentence and the spec case.
