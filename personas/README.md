# Persona packs

Who Iris is and how she speaks is data, like a language: one directory here per character. `crates/iris-agent/build.rs`
compiles each directory that has a `persona.toml` into the agent, and `crates/iris-agent/src/persona.rs` reads and
checks it. Nothing else lists the packs: adding a character means adding a directory. Changing the character needs no
change to the code (docs/adr/0008, decisions 12 and 17). Two packs are here: `iris`, the standard one, and `tilvar`, a
formal secretary who shows that another character is only data. Both figures are invented; a pack never plays a
known character or a real person.

```
personas/
  config.toml          what holds for every pack: the standard pack, the token limit of a text
  <id>/
    persona.toml       name, form of address, self-will, bounds of the disposition, voice and avatar
    persona.en.md      who she is, how she speaks, what she leaves out; in English (required)
    persona.de.md      the same in German; every language without its own file gets the English one
```

## persona.toml

```toml
id = "iris"                # the directory name
name = "Iris"
address = "informal"       # how she addresses the user: informal (du, tu) or formal (Sie, vous)
self_will = 1              # optional, 0 to 2, standard 1: 0 matter-of-fact, 1 says her opinion and does it anyway,
                           # 2 may decline minor things; time-critical actions are always carried out
voice = "…"                # optional placeholder, not used yet
avatar = "…"               # optional placeholder, not used yet
languages = ["de", "en"]   # the languages with a persona.<code>.md, "en" among them

[disposition]              # optional: the bounds of the later disposition (roadmap C4)
steps = 1                  # 0 to 3: how far each of its values may move away from the baseline
sentences = 2              # 0 to 5: how many sentences it may hold
```

`id`, `name`, `address` and `languages` are required. The loader refuses a pack with a missing or unknown field, a
value out of range, an empty name, an `id` that is not its directory, a `languages` list without `en`, a language
without its text, a text not named in `languages`, an empty text and a text over the budget; each error names the
pack, the file and the field.

`address` picks one of the two sentences in the table `[address]` of `lang/agent/<code>.toml`, which follows the
pack's text. It holds even when the user chooses the other form themselves. The pack's text does not mention the form
of address, so that the app can make it a setting later (roadmap C6). `self_will`, the disposition, `voice` and
`avatar` are read and checked but change nothing yet: self-will comes with package 1.13, the disposition with C4, the
choice in the app with C6.

## persona.\<code\>.md

Plain text, the opening of the system instruction: who she is, her tone, what she leaves out. It describes character
only. How the tools are used, what needs a confirmation, the clock and the format of an answer are the technical rules
in `lang/agent/<code>.toml` and hold for every character; the text neither repeats nor changes them. It is sent as it
is, without Markdown formatting, and the model reads every token of it in every request, so it stays short.

Whatever the tone, a pack's text says two things, because they are about what she says and not about the tools: an
answer to something done names the values from the tool's result (only so does the user notice that 10 minutes became
60), and she refers only to what was said, is known or was returned. The tone comes on top of that, never in its
place. The text holds no example sentences: a small model tends to repeat them. The eval cases `evals/antwort_*.toml`
check both as far as words can.

## The system instruction

The order is fixed (`crates/iris-agent/src/prompt.rs`, tested):

1. the pack's text for the language of the request (or the English one), and on the next line the sentence for its
   form of address (`lang/agent/<code>.toml`, `[address]`);
2. the technical rules of `lang/agent/<code>.toml` (`rules`), with the turn's clock;
3. what the user let Iris keep about them, when there is some.

A blank line separates the parts. Another pack changes the first part and nothing else (tested with every pack here).

## Budget

A text may have at most `max_tokens` tokens (`config.toml`, 800). The core has no tokenizer, so it counts one token per
three bytes of UTF-8 (`crates/iris-agent/src/tokens.rs`). Measured against the tokenizers of `scripts/count-tokens.py`
on 21 December 2026, that is an upper bound for German and English text:

| text | bytes | estimate | o200k_base | Qwen2.5 |
|---|---:|---:|---:|---:|
| rules in German (before this split) | 1362 | 454 | 321 | 380 |
| rules in English (before this split) | 1259 | 420 | 278 | 280 |
| German prose, 287 characters | 290 | 97 | 70 | 86 |
| German words full of umlauts, 85 characters | 98 | 33 | 23 | 30 |

The packs, measured the same way on 22 December 2026:

| text | bytes | estimate | o200k_base | Qwen2.5 |
|---|---:|---:|---:|---:|
| `iris`, German | 1784 | 595 | 435 | 503 |
| `iris`, English | 1772 | 591 | 389 | 390 |
| `tilvar`, German | 663 | 221 | 163 | 196 |
| `tilvar`, English | 592 | 198 | 133 | 134 |

## The core is fixed

Only the user writes a pack, by changing these files or, later, by importing one in the app. No tool writes it, no
module gets a path to it, and memory upkeep does not read it (docs/adr/0008, decision 17). The loader only reads what
the build compiled in and hands out values without setters. `crates/iris-agent/tests/persona_read_only.rs` checks
that no action and no module names the persona and that no code but the loader and its build script names these
files.
