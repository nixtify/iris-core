---
name: add-capability
description: Add a feature Iris can do, or a new action to an existing feature (a new tool for the model), end to end - the module in iris-core and, for an action the phone carries out, the capability in the Android app. Use for "Iris should be able to ...", a missing tool or a new host action.
---

A feature is one directory, `modules/<id>/`. Its format is in `modules/README.md`; read it first. Nothing else lists the
modules: `crates/iris-core/build.rs` finds the directory and the tool appears for every host whose profile and
capabilities fit.

1. **Decide who carries it out.**
   - Pure logic on the user's own data (timers, lists, notes, conversions): a core skill, `exec = "skill:<skill id>"`.
     Its `act` in `crates/iris-skills/src/<skill>.rs` gets the checked arguments; it matches the action id and returns
     a `Reply`. Words it says are messages in the skill's language data, never Rust strings. The model gets only the
     reply's data (`with_data`, `with_error`): facts and codes, no sentence; add them to "What the core's skills
     return" in `docs/AI_INTEGRATION.md` and to `crates/iris-cli/tests/tool_results.rs`.
   - Anything only the device can do (contacts, calendar, sensors, other apps, the school server): `exec = "host"`.
     The core validates, asks `Phone::prepare(action, json)` whom or what it is really about, and then calls
     `Phone::call(action, json, consent)`; the app answers with one JSON object each.
   - Either way a result carries plain dates, no weekday and no "tomorrow": the core adds the day for the model. A new
     field for free words goes into `WORDS` in `crates/iris-agent/src/days.rs`.
   - An existing module when the action belongs to that feature (`timer.extend` into `modules/timer`), else a new
     directory. One feature per module; the action id is `<module id>.<verb>`.
2. **Write `module.toml`.** Arguments with the narrowest kind and real bounds (`max`, `min`, `values`): the core rejects
   anything outside them before any side effect. `text` for a plain phrase (no punctuation inside), `line` for a title
   or name that is stored, shown, compared or passed on as it is, `message` for free text to a person or service. Risk:
   `read`, `act`, `send`, `delete`, `pay`; send, delete and pay always wait for the user's yes, and `confirm = true`
   makes any action wait. An action that puts something into later requests, as `memory.remember` does, gets
   `confirm_after_results = true`. `need` names the host capabilities (`crates/iris-core/src/host.rs`, `Capability`); a
   new capability is a new variant there plus its name in the app.
   `profiles`: `mobile` only for phone hardware.
3. **Write `lang/de.toml` and `lang/en.toml`.** A word for the module in `[steps]`, shown while it works. One sentence per tool saying what it does and when to use it; argument
   descriptions only where name and kind do not say enough. These sentences are what the model reads: precise,
   short, no examples with real people. If the local network has a label for the feature, put it under `[labels]`
   with `title` and `name`. An action that can wait for the user's yes gets a line under `[confirm]`: the words that
   name it, and for send, delete and pay the sentence that agrees (`modules/README.md`).
4. **Write `specs.toml`.** At least one German and one English sentence per action with the exact call a good model
   makes. Invented names and places only. The test clock is Wednesday, 2026-11-18, 14:00, Europe/Berlin.
5. **For `exec = "host"`: write the return format** in `docs/AI_INTEGRATION.md`, "What the phone returns": the fields
   of `ok: true`, and nothing beyond what the model needs (no ids, no raw contact data). Add the action to the table
   "The actions". Return contacts, phone numbers, addresses and places as named fields: the privacy filter (not built
   yet, docs/adr/0007) masks them before a result reaches a model, and it finds them only there.
6. **Optional `SKILL.md`** in the module when the model needs guidance beyond the tool descriptions (an order of calls,
   when to ask back). Agent Skills format; `name` is the module id. It goes to the model with the module's tools, in
   English for every language and in at most 300 tokens; what may stand in it is in `modules/README.md`.
7. **Verify** with the `verify` skill. `crates/iris-ffi/tests/agent_tools.rs` plays every spec through the boundary to
   its executor; `crates/iris-core/src/modules/tests.rs` checks the module against its directory.
8. **The app side** (only for `exec = "host"` or a new capability): after the iris-core PR is merged to `main`, open the
   iris-android PR that moves the `core` submodule to that commit and adds the capability there, as its
   `docs/CONTRIBUTING.md` describes under "Something new the phone does for the model" (one class per action under
   `app.iris.capabilities.<module>`, bound in the module's own bindings file, answering the format from step 5, with a
   Robolectric test). Link both PRs and say which is merged first.

In the PR: the example sentences, what the tests prove (validation, executor reached, confirmation), and what only a
device can show (permissions, the other app's behaviour).
