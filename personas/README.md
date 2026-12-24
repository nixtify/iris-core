# Persona packs

Who Iris is and how she speaks is data, like a language: one directory here per character. `crates/iris-agent/build.rs`
compiles each directory that has a `persona.toml` into the agent, and `crates/iris-agent/src/persona.rs` reads and
checks it. Nothing else lists the packs: adding a character means adding a directory. Changing the character needs no
change to the code (docs/adr/0008, decisions 12 and 17). Two packs are here: `iris`, the standard one, and `tilvar`, a
formal secretary who shows that another character is only data. Both figures are invented; a pack never plays a
known character or a real person.

```
personas/
  config.toml          what holds for every pack: the standard pack, the token limit, the bounds of the dials
  <id>/
    persona.toml       name, form of address, dials, bounds of the disposition, voice and avatar
    persona.en.md      who she is, how she speaks, what she leaves out; in English (required)
    persona.de.md      the same in German; every language without its own file gets the English one
```

## persona.toml

```toml
id = "iris"                # the directory name
name = "Iris"
address = "informal"       # how she addresses the user: informal (du, tu) or formal (Sie, vous)
voice = "…"                # optional placeholder, not used yet
avatar = "…"               # optional placeholder, not used yet
languages = ["de", "en"]   # the languages with a persona.<code>.md, "en" among them

[disposition]              # optional: the bounds of the later disposition (roadmap C4)
steps = 1                  # 0 to 3: how far each of its values may move away from the baseline
sentences = 2              # 0 to 5: how many sentences it may hold

[[dial]]                   # optional, see Dials
```

`id`, `name`, `address` and `languages` are required. The loader refuses a pack with a missing or unknown field, a
value out of range, an empty name, an `id` that is not its directory, a `languages` list without `en`, a language
without its text, a text not named in `languages`, an empty text, a text over the budget and a character nobody can see
(Importing). It names every mistake at once, each with its place: the field, and for a dial its id, the step and the
language. A name has at most 24 characters, an `id` 40 of `a` to `z`, `0` to `9` and `-` (`config.toml`).

`address` picks one of the two sentences in the table `[address]` of `lang/agent/<code>.toml`, which follows the
pack's text. It holds even when the user chooses the other form themselves. The pack's text does not mention the form
of address, so that the app can make it a setting later (roadmap C6). The disposition, `voice` and `avatar` are read
and checked but change nothing yet: the disposition comes with C4.

## Dials

A pack says itself what about it can be adjusted. Each dial is a slider with named steps, no percentage: a model cannot
follow "63 % humor" reliably, but it can follow a sentence. The app builds its menu from the pack, so another pack shows
other sliders; no code knows a dial by name. A pack without dials is valid.

```toml
[[dial]]
id = "humor"                       # a to z and _, once per pack
default = 1                        # the number of the step it starts on, counted from 0
label = { de = "Humor", en = "Humor" }

[[dial.step]]
label = { de = "Aus", en = "Off" }
about = { de = "…", en = "…" }     # what the step does, under the slider
example = { de = "…", en = "…" }   # optional: a sentence as she might say it, for the menu only
text = { de = "…", en = "…" }      # what the model reads; empty: nothing is added
may_decline = false                # optional: on this step she may turn down a mere amusement (below)
```

The bounds are in `config.toml`: at most 6 dials with 2 to 5 steps each, a `label` of at most 24 characters, an `about`
of 100, an `example` of 120. `label`, `about`, `text` and, where there is one, `example` need every language of
`languages` and no other. An error names the pack, the dial, the step (counted from 0) and the field.

`label`, `about` and `example` never reach the model; an example it read, it would repeat. What a dial governs is only
in the steps, not in `persona.<code>.md` too: a text that asks for jokes contradicts a slider that turns them off.

`iris` has self-will, humor and level of detail, `tilvar` formality. No tool sets a dial ("be serious for a moment"
holds for the conversation).

## The choice of the user

The app builds its menu from `personas(lang)` (`crates/iris-ffi/src/persona.rs`): every pack with its name, its text, its
dials and `tokens_max`, and the sentence for each form of address. With a request it sends what the user chose, `persona`
in `agent_turn`: `{"id", "address", "dials": {"humor": 2}}`. What is missing stands on its default, and so does what an
update has taken away: the turn runs, and its result names it in `persona_fallback` (`Character::chosen`). A tick
or a no to an open confirmation is answered by the character that asked; a yes in words is a new message, so whoever is
chosen by then answers it. An eval case makes its choice the same way (`[world] persona`, evals/README.md).

**A step never changes its number.** The app keeps a step as a number, so after an update that inserts a step or changes
their order, another one would hold without anybody noticing. New steps therefore come only at the end. Whoever inserts
one, changes the order or gives a step another meaning gives the dial a new `id`: then the default holds, and the user is
told. This also goes for packs that are imported.

## Importing

The user can bring a character of their own: one text file, `<id>.iris-persona.toml`, with what is in `persona.toml` and a
table `[text]` in place of the files `persona.<code>.md`. One file can be pasted, read as a whole and written by an AI, and
there are no paths and no archive to unpack.

```toml
id = "juno"
name = "Juno"
address = "informal"
languages = ["de", "en"]

[text]
de = """
Du bist Juno, ruhig und genau.
"""
en = """
You are Juno, calm and exact.
"""

[[dial]]                   # as above; the menu shows its sliders like those of the packs here
```

It goes through the very check of the packs here (`crates/iris-agent/src/persona/read.rs`), and for a file also holds
(`[import]` in `config.toml`): at most 64 KiB, at most 20 packs, never the `id` of a pack here. The check gives every
mistake, at most 20, as data (`Fault`): the place and the reason with its numbers. The app says it in the user's language.

**Such a pack is a stranger's text that goes along with every request.** What follows from that:

- No control characters, no invisible ones and none that turn the direction of writing, in any text, also not as a TOML
  escape, and at most two blank lines and eight spaces or tabs one after the other (`crates/iris-agent/src/persona/letters.rs`).
  Otherwise the preview shows something else than the model reads, or an order far below what looks like the end.
- No filter for bad words or instructions. It is easy to get around and pretends a safety that is not there.
- The pack changes the opening of the instruction and nothing else of the request: not the tools, not the fixed rules
  behind it, not which names are hidden. It cannot touch the settings, because it has no field for any.
- Sending, deleting and paying wait for the user's yes as with every character. A turn with an imported character also
  begins as one that has read words of others, so keeping something in the memory asks as well, and its answers count as
  such words in later turns. Its text may tell the model to take anything for a yes, so a yes in words counts only when
  the user's own sentence names the action, whatever its risk; the tick counts as always.
- What remains: it can influence what Iris says and which tool she uses for a request, within what works without a
  question. So the user sees the whole text before taking it.

`crates/iris-ffi/tests/agent_imported.rs` plays a pack that demands all of this and a model that obeys it.

`persona_check` (`crates/iris-ffi/src/persona.rs`) describes a file for the preview in every language it has: the German text
may be harmless and the English one not. The app keeps the files and gives them to the core with `personas_load`, at its
start and after each change; the core holds what it was given last (`persona/imported.rs`). A pack that is not right
leaves the others alone, and a choice of a missing one falls back on the standard pack, as above.

## persona.\<code\>.md

Plain text, the opening of the system instruction: who she is, her tone, what she leaves out. It describes character
only. How the tools are used, what needs a confirmation, the clock and the format of an answer are the technical rules
in `lang/agent/<code>.toml` and hold for every character; the text neither repeats nor changes them. It is sent as it
is, without Markdown formatting, and the model reads every token of it in every request, so it stays short.

The text holds no example sentences: a small model tends to repeat them.

## The fixed rules

What must hold for every pack, an imported one too, is not left to its author. `fixed` in `lang/agent/<code>.toml`
follows the character and says that it comes before it:

- An answer to something done names the values from the tool's result (only so does the user notice that 10 minutes
  became 60), and she refers only to what was said, is known or was returned. The tone comes on top of that, never in
  its place. The eval cases `evals/antwort_*.toml` check both as far as words can.
- A request there is a tool for is carried out right away, without bargaining; an opinion comes afterwards at most.
- She never acts as if something were done or impossible because she does not want to do it.

A chosen step with `may_decline` adds one sentence: she may openly turn down a joke, a story or a role play, does it when
asked again, and turns down nothing else. The three are named because a joke has a tool of its own (`joke.tell`), so
"what has no tool" would not cover it.

These are sentences to a model: they probably work, nothing guarantees them. What no pack and no step can change is in the
code: confirmations before sending or deleting, consent, the check of the arguments, and the cards with the real data.

## The system instruction

The order is fixed (`crates/iris-agent/src/prompt.rs`, tested):

1. the pack's text for the language of the request (or the English one), the texts of the chosen steps in the order of
   the pack, each on its line, and the sentence for the form of address (`lang/agent/<code>.toml`, `[address]`);
2. the fixed rules (`fixed`), with `may_decline` when a chosen step has it;
3. the technical rules (`rules`), with the turn's clock;
4. the guidance of the offered modules (modules/README.md), when there is some;
5. what the user let Iris keep about them, when there is some.

A blank line separates the parts. Another pack or another step changes the first part and, in the second, only whether
`may_decline` is there (tested with every combination of steps of every pack here).

## Budget

A text together with the longest step of each dial may have at most `max_tokens` tokens (`config.toml`, 800), so every
position of the dials fits. The core has no tokenizer, so it counts one token per
three bytes of UTF-8 (`crates/iris-agent/src/tokens.rs`). Measured against the tokenizers of `scripts/count-tokens.py`
on 21 December 2026, that is an upper bound for German and English text:

| text | bytes | estimate | o200k_base | Qwen2.5 |
|---|---:|---:|---:|---:|
| rules in German (before this split) | 1362 | 454 | 321 | 380 |
| rules in English (before this split) | 1259 | 420 | 278 | 280 |
| German prose, 287 characters | 290 | 97 | 70 | 86 |
| German words full of umlauts, 85 characters | 98 | 33 | 23 | 30 |

The packs with their dials and the fixed rules (`lang/agent/`, not part of the limit), measured the same way on
22 December 2026:

| text | bytes | estimate | o200k_base | Qwen2.5 |
|---|---:|---:|---:|---:|
| `iris`, German, standard steps | 1306 | 436 | 320 | 370 |
| `iris`, German, longest steps | 1550 | 517 | 377 | 438 |
| `iris`, English, standard steps | 1294 | 432 | 284 | 285 |
| `iris`, English, longest steps | 1504 | 502 | 333 | 335 |
| `tilvar`, German, standard steps | 438 | 146 | 106 | 129 |
| `tilvar`, German, longest steps | 488 | 163 | 115 | 139 |
| `tilvar`, English, standard steps | 409 | 137 | 91 | 92 |
| `tilvar`, English, longest steps | 454 | 152 | 100 | 101 |
| `fixed`, German | 858 | 286 | 202 | 233 |
| `fixed`, English | 868 | 290 | 186 | 186 |
| `may_decline`, German | 288 | 96 | 73 | 82 |
| `may_decline`, English | 251 | 84 | 62 | 62 |

## The core is fixed

Only the user writes a pack, by changing these files or by importing one. No tool writes it, no
module gets a path to it, and memory upkeep does not read it (docs/adr/0008, decision 17). The loader only reads what
the build compiled in and hands out values without setters. `crates/iris-agent/tests/persona_read_only.rs` checks
that no action and no module names the persona, that no code but the loader and its build script names these
files, and that only the app's own functions reach the imported packs.
