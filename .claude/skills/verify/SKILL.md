---
name: verify
description: Check a change to iris-core before calling it done or opening a PR. Use after editing Rust code, language files, specs or the FFI.
---

Run from the repository root, in this order, and report each result as it came out:

1. `cargo test --workspace --locked`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. For a change to how a sentence is understood: `cargo run -p iris-cli -- --lang de "<the sentence>"` (and `--lang en` when English changed) and read the reply.

Notes:
- The brain golden test needs ONNX Runtime 1.28 on `LD_LIBRARY_PATH` and fails with `dlopen failed` without it; install it as `.github/workflows/ci.yml` does rather than reporting that failure as a code bug. If `models/brain` is missing the test prints "skipped" and returns: report it as skipped, not passed.
- Pending specs in `specs/pending/` are reported, not failing. A pending spec that now passes can move to `specs/`.
- If `iris-ffi` changed, the Android app needs new bindings: follow the `ffi-change` skill.
