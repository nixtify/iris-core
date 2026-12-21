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

## module.toml

```toml
[module]
id = "timer"                                  # the directory name
group = "clock"                               # optional: modules whose labels may be offered side by side
base = false                                  # true: its tools go with every request (memory, entry); keep it rare
profiles = ["mobile", "desktop", "server"]    # where the module makes sense; a host gets only its own

[labels]                                      # the local network's labels (acts) of this feature
timer_set = { context = "timer set" }         # context: how the network's input names it, as it was trained
timer_query = {}

[[action]]
id = "timer.set"                              # "<module id>.<verb>"; the tool's function name is timer_set
risk = "act"
exec = "skill:timer"
need = ["schedule"]
args = [{ name = "seconds", kind = "seconds", required = true, min = 1, max = 86400 }]
```

- `exec`: `skill:<id>` is that core skill's `act`; `core` is the engine itself (undo); `host` means the app carries it
  out (`Phone::call` with the action id, return format in docs/AI_INTEGRATION.md).
- `need`: capabilities the host must have, or the action is neither offered nor accepted.
- `args`: `name`, `kind` (text, texts, message, seconds, int, number, expression, date, time, enum, weekdays, bool),
  `required`; text and message: `max`; seconds, int and number: `min`, `max`; texts: `max`, `count`; enum: `values`.
  `text` is a plain phrase that may reach a parser (no sentence punctuation inside); `message` is free text for a
  person or a service.
- `moment`: `[date argument, time argument, date optional]`. The pair is one point in time on the turn's clock, which
  must lie more than a minute ahead; the core hands the executor its `at_ms`.
- `confirm`: the user confirms before it is carried out, whatever its risk.
- `risk`: `read` (only looks), `act` (changes something on the phone that the user can see and undo), `send` (reaches
  another person), `delete` (removes the user's data), `pay` (costs money). send, delete and pay are only carried out
  after the user confirmed them, whoever proposed them.

## lang/<code>.toml

```toml
[tools]
"timer.set" = "Start a countdown timer."

[args]
"timer.set.label" = "What the timer is for, such as pasta."

[labels]
timer_set = { title = "Set a timer …", name = "setting a timer" }
```

`[labels]`: when the local network is unsure, `title` is a heading to tap (no title: the label is not offered) and
`name` names the function in a question back ("Do you mean setting a timer or …?"). Every label the network knows
belongs to exactly one module (`crates/iris-brain/tests/labels.rs`); a module may have labels and no actions
(`smalltalk`, `dialog`).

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

`name` is the module id.
