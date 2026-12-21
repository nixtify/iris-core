# Commands
- All tests: `cargo test --workspace --locked`
- Lint: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- One spec file: `cargo run -p iris-cli -- spec specs/<name>.spec`
- Try a sentence: `cargo run -p iris-cli -- --lang de "Erinnere mich um fünf an den Müll"`

# Conventions
- A feature is a module: one directory `modules/<id>/` with its actions, the words the model sees, example sentences and optional guidance (`modules/README.md`). `build.rs` finds it; nothing else lists it. Adding a capability end to end: `.claude/skills/add-capability`.
- No user-facing words in Rust code. Words live in `lang/*.toml`, the modules' `lang/` and the skills' `data/` TOML files, so a language is added by adding files.
- A sentence that goes wrong becomes a spec line before the fix, so it stays fixed.
- One responsibility per file, and keep files under 400 lines where possible: a reviewer reads a file whole, and an AI working on it holds it in its context. CI fails a PR that adds or changes a `.rs` file of more than 600 lines (`scripts/file-size.py`); files that were longer before are in `.github/file-size-allowlist.txt` and may only shrink.
- No platform code here. Apps reach the core through `iris-ffi` and implement the host side; the boundary stays narrow JSON (docs/adr/0006).
- Direction of the rebuild (docs/adr/0007): every action becomes a typed tool with a schema, the LLM calls tools natively, executors get checked arguments and never re-parse sentences. The JSON plan of contract v2 is gone; the agent loop is `iris-agent`.

# Gotchas
- `cargo test` needs ONNX Runtime 1.28 on `LD_LIBRARY_PATH` (the brain loads it at run time). Without it the brain golden test fails with `dlopen failed`; that is the setup, not the code. CI's download and hash are in `.github/workflows/ci.yml`.
- iris-android pins this repo as a submodule and must only point at commits on `main`: a commit that exists only on a deleted branch breaks its clone.
- A change to `iris-ffi` breaks the Android app until its bindings are regenerated, so it ships with a matching iris-android PR.

# Git
- Branch from `main`, open a PR, squash-merge; merged branches are deleted by GitHub. Stack dependent PRs on each other.
- Merge only when the user says "merge".
