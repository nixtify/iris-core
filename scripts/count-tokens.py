#!/usr/bin/env python3
"""Counts the input tokens of what a request sends before the first answer, as printed by
`cargo run -p iris-agent --example tool_tokens`: the system instruction, every tool (before the selection) and the
selected tools. A measuring tool, not part of Iris.

    pip install tiktoken "tokenizers==0.21.1"
    python3 scripts/count-tokens.py requests.jsonl [qwen-tokenizer.json]

Tokenizers: o200k_base (tiktoken, the encoding of OpenAI's GPT-4o family) and, if a tokenizer.json is given, a
Hugging Face tokenizer such as Qwen2.5's. Each provider wraps tools in its own chat template, which adds a few tokens
per tool; the JSON of the `tools` array is counted here, so the numbers are a lower bound and comparable to each other.
"""
import json
import sys

import tiktoken


def counters(argv):
    o200k = tiktoken.get_encoding("o200k_base")
    out = [("o200k_base", lambda s: len(o200k.encode(s)))]
    if len(argv) > 2:
        from tokenizers import Tokenizer

        hf = Tokenizer.from_file(argv[2])
        out.append(("qwen2.5", lambda s: len(hf.encode(s).ids)))
    return out


def main(argv):
    rows = [json.loads(line) for line in open(argv[1], encoding="utf-8") if line.strip()]
    for name, count in counters(argv):
        print(f"\n{name}")
        print(f"| request | likely modules | system | tools before | tools after | before total | after total |")
        print("|---|---|---:|---:|---:|---:|---:|")
        sums = [0, 0, 0, 0, 0]
        for r in rows:
            system = count(r["system"])
            before = count(json.dumps(r["all"], ensure_ascii=False))
            after = count(json.dumps(r["selected"], ensure_ascii=False))
            values = [system, before, after, system + before, system + after]
            sums = [a + b for a, b in zip(sums, values)]
            print(f"| {r['text']} | {', '.join(r['likely']) or '-'} | " + " | ".join(str(v) for v in values) + " |")
        n = len(rows)
        print("| **mean** | | " + " | ".join(str(round(s / n)) for s in sums) + " |")


if __name__ == "__main__":
    main(sys.argv)
