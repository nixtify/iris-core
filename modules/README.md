# Modules

Every feature of Iris is one directory here. `crates/iris-core/build.rs` compiles each directory that has a
`module.toml` into the engine, and `crates/iris-core/src/modules.rs` reads it. Nothing else lists the modules:
adding a feature means adding a directory. How to add a capability end to end, including the app's side, is in
`.claude/skills/add-capability/SKILL.md`.

```
modules/<id>/
  module.toml      the module, its actions (the tools) and its labels of the local network
  lang/de.toml     what the model is told about each tool and argument, in German
  lang/en.toml     the same in English (other languages fall back to it)
  specs.toml       example sentences, at least one per action (empty for a module without actions)
  SKILL.md         optional: guidance for the model, in the Agent Skills format
```

## Which modules a build has

`profiles` of `module.toml` decides twice. At build time the features `mobile`, `desktop` and `server` of `iris-core`
choose the platforms: a module is compiled in when one of its profiles is chosen. With none of the three every module
is in (`cargo test -p iris-core`). `cargo test --workspace` and `iris-cli` have the phone's modules, because `iris-ffi`
asks for `mobile`: a module without that profile is tested by the step "Build profiles" in CI. At run time `Host::profile` and the host's
capabilities decide what is offered (`Registry::available`), as before.

- The phone's library is `iris-ffi`, which asks for `mobile` by default. A desktop host depends on `iris-core` and
  `iris-skills` with `features = ["desktop"]` and on `iris-agent`; it does not depend on `iris-ffi` outside its tests.
- An app's own build adds `product` (`build-android.sh` does; a desktop app passes `iris-core/product`): it fails unless
  exactly one platform is chosen, so a dependency cannot bring another platform's modules in unnoticed, and `iris-ffi`
  fails unless that platform is the phone. A test build may have several.
- A skill in Rust that only one platform has is compiled the same way (`iris-skills`, the alarm skill). Do not add a
  feature per module: a new module needs its `profiles` and nothing else.
- `iris-cloud` has the feature `e2ee` (default) for Venice's encrypted models. `iris-agent` does without it, so a host
  that takes only the agent does not build attestation and what it brings.

## module.toml

```toml
[module]
id = "timer"                                  # the directory name
group = "clock"                               # optional: modules whose labels may be offered side by side
base = false                                  # true: its tools go with every request (memory, entry); keep it rare
plain_results = false                         # true: its results keep their names when names are hidden from the model
profiles = ["mobile", "desktop", "server"]    # where the module makes sense; a host gets only its own

[labels]                                      # the local network's labels (acts) of this feature
timer_set = { context = "timer set", acts = true }   # context: how the network's input names it, as it was trained
                                              # acts: it does something ("Stell den Timer nicht" must not do it)
timer_query = {}

[[action]]
id = "timer.set"                              # "<module id>.<verb>"; the tool's function name is timer_set
risk = "act"
exec = "skill:timer"
need = ["schedule"]
args = [{ name = "seconds", kind = "seconds", required = true, min = 1, max = 86400 }]
```

- `plain_results`: with `privacy` in the request, names and numbers in tool results are hidden from the model
  (docs/AI_INTEGRATION.md). The user decided that appointments, tasks, lists, reminders and school go out as they are; a
  new module leaves this out.
- `exec`: `skill:<id>` is that core skill's `act`; `core` is the engine itself (undo); `host` means the app carries it
  out (`Phone::call` with the action id, return format in docs/AI_INTEGRATION.md).
- `need`: capabilities the host must have, or the action is neither offered nor accepted.
- `args`: `name`, `kind` (text, texts, message, line, lines, markdown, id, seconds, int, number, expression, date, time, enum,
  weekdays, bool, objects), `required`; text, message and line: `max`; markdown: `max_bytes`, `nonempty`; seconds, int and
  number: `min`, `max`; texts and lines: `max`, `count`; enum: `values`; objects: `fields`, `count`. `text` is a plain phrase that may
  reach a parser (no sentence punctuation inside); `message` is free text for a person or a service, joined into one
  line. texts, lines and objects take one to `count` entries (20 when `count` is not given).
- `line` and `markdown` are content that is stored and shown and never reaches a parser, so any punctuation may stand in
  it. `line` is one line (a title, a name; `max` characters, 80 when not given), as the titles of tasks, appointments
  and reminders are; an argument that names such a thing by its title is a `line` too, or it could not repeat it. So is
  a name that is only compared or passed on: a place, an app, a sender, a school subject, a song, the words of a search.
  `lines` is a list of them (tags).
  `markdown` is text of several lines that arrives unchanged except that `\r\n` becomes `\n`; it may be empty. Control
  characters are refused, tabs and line breaks in `markdown` excepted. `max_bytes` (6144 when not given) counts the
  bytes of the value as a compact JSON string with its quotes, because an escape doubles a character; the schema tells
  the model half as many characters. With `nonempty = true` white space alone is refused (`text`).
- `id` is the short id of one thing, as an earlier result named it (`choices`, `note.search`): one word, at most
  `max` characters (16 when not given). The executor finds the thing with it, and with nothing else when it is given.
- `unless` names another, optional argument of the same action that says the same more exactly: `from` has
  `unless = "id"`. In a call with that one, this one is neither needed nor looked at, so a name that is longer than its
  `max` does not stand in the way of its `id`. The schema does not list it as required; a call with neither is
  still refused with `missing_field` when it has `required = true`.
- `objects`: many structured entries in one call. `fields` are declared like arguments, with any other kind and its
  limits; a field is never `objects` itself (one level only, the loader refuses more). Each entry is checked by its
  fields' rules, and one entry that does not fit rejects the whole call; nothing is dropped. The executor reads the
  entries with `Args::objects`.

  ```toml
  args = [{ name = "items", kind = "objects", required = true, count = 30, fields = [
    { name = "text", kind = "text", required = true, max = 40 },
    { name = "quantity", kind = "number", min = 0, max = 10000 },
    { name = "unit", kind = "enum", values = ["piece", "g", "kg", "l"] },
  ] }]
  ```
- Size: a call is at most 8 KiB (`tool::MAX_ARGUMENTS_BYTES`), measured as compact JSON: how the model writes it
  (indentation, `\u` escapes, `1.000`) does not count, only a text over 32 KiB is not parsed at all. The loader refuses an
  action whose largest call would be larger (`actions::largest_object`: every argument present, lists at `count`, values
  at their longest, two bytes per character of text), so lower `count`, `max` or `max_bytes` until it fits. Two bytes
  cover ASCII with its escapes and the letters of Latin, Greek and Cyrillic script. A call at its limits with many characters of three or four
  bytes (`„`, `€`, emoji, Chinese, Hindi) can still be refused as `too_large`.
- A call that does not fit is refused with a reason the model reads, and the place where one value is at fault:
  `{"ok":false,"error":"choice","at":"items[14].unit"}`. `at` is an argument (`seconds`), an entry of a list
  (`items[14]`, counted from 0) or a field of an entry; a call that is wrong as a whole has none. The reasons are the
  same for an argument and for a field of an entry: `unknown_field`, `missing_field` (also for `null`), `count` (a list
  empty or too long), `too_large` (without `at` the call, with `at` a markdown value over its `max_bytes`), `malformed`
  (not a JSON object, or a value of the wrong type), or the kind's own (`text`, `number`, `choice`, `date`, `time`,
  `past`, `duration`).
- `moment`: `[date argument, time argument, date optional]`. The pair is one point in time on the turn's clock, which
  must lie more than a minute ahead; the core hands the executor its `at_ms`.
- `confirm`: the user confirms before it is carried out, whatever its risk.
- `confirm_after_results`: the user confirms it when the model has already read a result in the same turn (what any
  action returned, or the choices of one that could not be carried out). A notification or a research answer can say
  "remember that …", and the model may follow it, also a turn later, when Iris's answer repeats it.
  Set it for every action that puts something into later requests (`memory.remember`); its risk stays what the action
  does. Such an action must return nothing that others wrote: its own result does not count, or "remember this too"
  would ask. No list says which other results hold words of others: a new tool missing from it would open the gap
  unnoticed. A misspelt field of an action or an argument is refused by the loader.
- `preview`: a change of the workspace (`need` has `workspace`) that the user always sees before it counts. When the host
  shows drafts (`Engine::set_previews`), a call of it in a turn of the agent goes into a draft, and so does every change
  after it. One question about the whole draft at the end of the turn takes the place of a confirmation of its own: four
  deletions need one yes. Its result says `"preview": true`. Without such a host it runs like any other action. One that
  can only be done in a draft has `preview` in its `need` as well and is not offered there (`note.merge`). Other changes
  go into a draft when they are large; `crates/iris-store/DRAFTS.md` says when.
- An action that waits for the user's yes and names a thing of the core (a reminder, a conversation) has a
  `Skill::resolve`: it finds the thing before the question, so that the question carries its real name, and the action
  then acts on `Cx::target` alone. For an action of the
  phone the app does the same in `Phone::prepare` (docs/AI_INTEGRATION.md, "Before the question").
- `risk`: `read` (only looks), `act` (changes something on the phone that the user can see and undo), `send` (reaches
  another person), `delete` (removes the user's data), `pay` (costs money). send, delete and pay are only carried out
  after the user confirmed them, whoever proposed them.

## lang/<code>.toml

```toml
[tools]
"timer.set" = "Start a countdown timer."

[args]
"timer.set.label" = "What the timer is for, such as pasta."
"shop.order.items.unit" = "Unit of the quantity."   # a field of an objects argument: <action>.<argument>.<field>

[steps]
timer = "Timer"                                     # the module's word
"school.homework" = "Homework"                      # a word of its own for an action, where that says more

[labels]
timer_set = { title = "Set a timer …", name = "setting a timer" }
```

`[steps]`: what Iris works on while an action runs, shown beside a small ring: one or two plain words of at most 20
characters, a thing and not a sentence, without the name of a service. Every module with actions needs its word in every
language.

```toml
[confirm]
"notification.reply" = { words = ["send", "reply", "answer"], yes = "Yes, send it to {from}" }
```

`[confirm]`: every action that can wait for the user's yes has an entry. `words` are the beginnings of words that name the
action when the user agrees in a sentence. `yes` is the sentence the app offers for that, with `{argument}` for a value of
the question; one that sends names who gets it. An action with risk `act` that asks, or one that asks for an online
service, needs it too: while an imported character speaks, every yes in words must name the action. Without an entry the
general sentence of `lang/confirm/<code>.toml` (`any`) does, so there always is one. The tests fail when an entry is missing
or the core does not accept its own sentence.

`[labels]`: when the local network is unsure, `title` is a heading to tap (no title: the label is not offered) and
`name` names the function in a question back ("Do you mean setting a timer or …?"). Every label the network knows
belongs to exactly one module (`crates/iris-brain/tests/labels.rs`); a module may have labels and no actions
(`smalltalk`, `dialog`).

A label with `acts = true` in `module.toml` does something, and a "not" in its sentence asks for the opposite: the core
then answers itself, and the app never gets the sentence. Where the user's own words stand in it (a title, a fact, a
song), a "not" may belong to those; there `refused` is the regular expression for a sentence that asks for it not to be
done. `crates/iris-cli/tests/refused_actions.rs` lists every label and every intent of the skills; a new one goes there.

Every action needs a tool description in every language; an argument only where its name and kind do not say
enough. How a value of each kind is written (dates, times) is said once for all modules in `lang/<code>.toml`,
`[tool_kinds]`.

## specs.toml

What a user says and the call a model is expected to make for it. `crates/iris-ffi/tests/agent_tools.rs` plays the
model with exactly these calls and checks that each passes the registry, reaches its executor with the checked
values, and waits for the user's yes where it must. Invented examples; the test's clock is Wednesday, 2026-11-18,
14:00 in Berlin.

```toml
[[case]]
text = "Stell einen Timer auf zehn Minuten für die Nudeln"
calls = [{ tool = "timer_set", args = { seconds = 600, label = "Nudeln" } }]
```

`"<Title>"` as an `id` stands for the short id of the note with that title, among the few the test creates before.

`lang = "en"` marks an English sentence. Sentences the model answers without any tool are in
`specs/agent_no_tool.toml`.

## SKILL.md

```markdown
---
name: timer
description: When to load this guidance, in one sentence.
---
How the model should use the module's tools.
```

`name` is the module id, `description` says what the guidance is about; only the text after the front matter goes to the
model. It gets that text when it gets the module's tools, and once (`crates/iris-agent/src/guidance.rs`):

- For a module on offer from the start, in the system instruction after the rules and before the memory, with the
  module's id in front (`timer: …`).
- For a module loaded with `load_module`, in the result of that call: `"guidance": {"timer": "…"}`.
- Not at all while the host can carry out none of the module's actions.

Write it for the model, never for the user:

- **In English, for every language.** The user never sees it, and one text cannot drift apart from a second one. Iris
  still answers in the user's language; the system instruction says so.
- **Only what the tools do today**, and only what a tool's description cannot say: which lookups belong together, when
  another module fits better. What the model must know before it has chosen a module belongs in `rules` in
  `lang/agent/<code>.toml`.
- **No** example sentences to repeat, nothing about a real person, no rule about tone or about asking for a yes (that is
  `risk` and `confirm`).
- **At most 300 tokens**, counted as one per three bytes (`crates/iris-agent/src/tokens.rs`); a test refuses a longer
  one. In the system instruction all guidance together has 800 tokens. When the modules on offer have more, the likeliest
  come first and the rest is left out; `agent_turn` names those modules in `guidance_left_out`.

It is part of every request that offers the module, so each sentence has to earn its place. After a change, bring the
cassettes up to date (`evals/README.md`).
