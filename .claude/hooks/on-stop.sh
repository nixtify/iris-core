#!/usr/bin/env bash
# Stop hook: Claude may only finish while the core's tests pass.
# Exit 0 lets Claude stop; exit 2 sends the failure back so it keeps working.
# After three failed attempts in a row it gives up, so a check that cannot pass does not loop forever.
set -u
cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}" || exit 0

# Only check when Rust code, language data or specs changed in this working tree.
if git diff --quiet HEAD -- crates lang specs actions Cargo.toml Cargo.lock 2>/dev/null \
   && [ -z "$(git ls-files --others --exclude-standard -- crates lang specs actions)" ]; then
  echo "no core changes"
  exit 0
fi

state=".git/iris-stop-attempts"
attempts=$(cat "$state" 2>/dev/null || echo 0)

if out=$(cargo test --workspace --locked -q 2>&1); then
  rm -f "$state"
  echo "tests pass"
  exit 0
fi

if echo "$out" | grep -q "dlopen failed"; then
  echo "ONNX Runtime 1.28 is not on LD_LIBRARY_PATH, so the tests cannot run here; not blocking" >&2
  exit 0
fi

attempts=$((attempts + 1))
echo "$attempts" > "$state"
if [ "$attempts" -ge 3 ]; then
  rm -f "$state"
  echo "tests still fail after 3 attempts; stopping so the user can look" >&2
  echo "$out" | tail -40 >&2
  exit 0
fi

echo "cargo test failed (attempt $attempts of 3). Fix the cause; do not skip or weaken tests." >&2
echo "$out" | tail -40 >&2
exit 2
