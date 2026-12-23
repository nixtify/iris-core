# Commands
- All tests: `cargo test --workspace --locked`
- Lint: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- One spec file: `cargo run -p iris-cli -- spec specs/<name>.spec`
- Try a sentence: `cargo run -p iris-cli -- --lang de "Erinnere mich um fünf an den Müll"`
- Evals against their cassettes, offline: `cargo run -p iris-cli -- eval all` (`evals/README.md`)

# Conventions
- A feature is a module: one directory `modules/<id>/` with its actions, the words the model sees, example sentences and optional guidance (`modules/README.md`). `build.rs` finds it; nothing else lists it. Adding a capability end to end: `.claude/skills/add-capability`.
- No user-facing words in Rust code. Words live in `lang/*.toml`, the modules' `lang/` and the skills' `data/` TOML files, so a language is added by adding files.
- A sentence that goes wrong becomes a spec line before the fix, so it stays fixed.
- One responsibility per file, and keep files under 400 lines where possible: a reviewer reads a file whole, and an AI working on it holds it in its context. CI fails a PR that adds or changes a `.rs` file of more than 600 lines (`scripts/file-size.py`); files that were longer before are in `.github/file-size-allowlist.txt` and may only shrink.
- No platform code here. Apps reach the core through `iris-ffi` and implement the host side; the boundary stays narrow JSON (docs/adr/0006).
- Direction of the rebuild (docs/adr/0007): every action becomes a typed tool with a schema, the LLM calls tools natively, executors get checked arguments and never re-parse sentences. The JSON plan of contract v2 is gone; the agent loop is `iris-agent`.
- Direction after 0007: `docs/adr/0008` (the model is the default, workspace and memory in `iris-store`, MCP through `iris-mcp`). The phases are in iris-android `docs/ROADMAP.md`.
- Notes, lists, reminders and memory are core data with typed tools; a host shows and edits them but does not own a second copy.
- The persona is data (`personas/<id>/`: `persona.toml`, `persona.<code>.md`) like language is; no character-specific words or rules in Rust, and no dial by its name. What must hold for every pack is in `fixed` of `lang/agent/*.toml`. No tool and no upkeep run may write a persona file.
- One model slot, no tiers: difficulty picks the reasoning level, and levels come from the provider's catalog.
- Every part of a request has a token budget (persona, profile, conversation, tools, tool results). A change that adds to the prompt says by how much.
- Updates to the user during work are for phase changes with a concrete result, never one per tool call; keep that rule in the language data, not in code.
- A changed data shape ships with its migration and a test that opens a database of the previous version.
- Behaviour that depends on the model's judgement gets an eval scenario (`cargo run -p iris-cli -- eval <name>`, `evals/`); deterministic behaviour gets a spec as before. Cases play back offline from their cassettes; a real run (`--record`) needs a key, costs money, is run by hand after the user agreed on scope and cost, and never in CI.

# Gotchas
- `cargo test` needs ONNX Runtime 1.28 on `LD_LIBRARY_PATH` (the brain loads it at run time). Without it the brain golden test fails with `dlopen failed`; that is the setup, not the code. CI's download and hash are in `.github/workflows/ci.yml`.
- iris-android pins this repo as a submodule and must only point at commits on `main`: a commit that exists only on a deleted branch breaks its clone.
- A change to `iris-ffi` breaks the Android app until its bindings are regenerated, so it ships with a matching iris-android PR.
- `iris-mcp` talks through the host's `Http` callback like the providers do. No async runtime and no HTTP client in the core.

# Git
- Branch from `main`, open a PR, squash-merge; merged branches are deleted by GitHub. Stack dependent PRs on each other.
- Merge only when the user says "merge".
