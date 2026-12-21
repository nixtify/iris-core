#!/usr/bin/env python3
"""Keeps source files small enough to review and to fit an AI's context.

A source file that a pull request adds or changes may have at most LIMIT lines. Files that were longer before the rule
are listed in the allowlist with their length then; such a file may shrink but not grow, and the list itself may only
lose entries or lower numbers. Run in CI with the pull request's base:

    python3 scripts/file-size.py origin/main

Without a base it checks every file (for a local look). Exits 1 on a violation and says what to do.
"""
import subprocess
import sys
from pathlib import Path

LIMIT = 600
EXTENSIONS = (".rs", ".kt")
ALLOWLIST = Path(".github/file-size-allowlist.txt")


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def parse(text: str) -> dict[str, int]:
    out = {}
    for raw in text.splitlines():
        line = raw.split("#", 1)[0].strip()
        if line:
            path, lines = line.rsplit(maxsplit=1)
            out[path] = int(lines)
    return out


def lines(path: str) -> int:
    return len(Path(path).read_text(encoding="utf-8", errors="replace").splitlines())


def main() -> int:
    base = sys.argv[1] if len(sys.argv) > 1 else None
    allowed = parse(ALLOWLIST.read_text()) if ALLOWLIST.exists() else {}
    problems = []

    if base:
        changed = git("diff", "--name-only", "--diff-filter=AMR", f"{base}...HEAD").split()
        try:
            before = parse(git("show", f"{base}:{ALLOWLIST}"))
        except subprocess.CalledProcessError:
            before = None  # the PR that brings the rule sets the list
        for path, n in allowed.items() if before is not None else ():
            if path not in before:
                problems.append(f"{ALLOWLIST}: {path} is new; the list may only shrink. Split the file instead.")
            elif n > before[path]:
                problems.append(f"{ALLOWLIST}: {path} rose from {before[path]} to {n}; the list may only shrink.")
    else:
        changed = git("ls-files").split()

    for path in sorted(p for p in changed if p.endswith(EXTENSIONS) and Path(p).exists()):
        n = lines(path)
        cap = allowed.get(path)
        if cap is not None:
            if n > cap:
                problems.append(f"{path}: {n} lines, more than the {cap} it had when it was allowed. Make it smaller, not longer.")
            elif n <= LIMIT:
                problems.append(f"{path}: {n} lines, now within {LIMIT}. Remove it from {ALLOWLIST}.")
        elif n > LIMIT:
            problems.append(f"{path}: {n} lines, more than {LIMIT}. Split it by responsibility (aim for under 400).")

    for p in problems:
        print(p)
    if not problems:
        print(f"file size: ok ({len(changed)} files looked at)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
