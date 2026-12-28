# Evals

An eval measures whether the agent gets a request right: the same world at the start, what the user says, and the
state the world must be in at the end. The conversation specs (`specs/`) check that a given tool call goes through;
an eval checks what the whole tool loop made of a sentence.

```
cargo run -p iris-cli -- eval all                 # every case here, against its cassette, offline
cargo run -p iris-cli -- eval termin_freitag      # one case
cargo run -p iris-cli -- eval path/to/case.toml   # a case elsewhere (its cassette is in cassettes/ beside it)
```

The request runs through `IrisCore::agent_turn` as in the app: the router, the local network that picks the likely
modules (`models/brain`, needs ONNX Runtime 1.28 on `LD_LIBRARY_PATH`), the tool loop, the core's skills and an eval
phone that answers from the case's `[world]`. Mode "only AI", one model.

`cargo test` plays every case here back against its cassette: a case must parse and run, its cassette must match
(see below), and a case with a hand-built cassette must pass or be pending. Real runs never happen in tests or CI;
the binary they build cannot even make one (the `record` feature is off).

## A case: `evals/<name>.toml`

```toml
title = "Termin am Freitag nachsehen und eine Stunde davor Zähneputzen eintragen"
pending = "why it cannot pass yet"     # optional: runs, is reported apart, never counts as passed

[world]                                # all optional
now = "2026-11-18T14:00"               # default: Wednesday 2026-11-18 14:00
zone = "Europe/Berlin"                 # default
lang = "de"                            # default
persona = { id = "iris", address = "formal", dials = { humor = 0 } }   # default: the standard pack, its form of
                                       # address, every dial on its default step
spoken = true                          # a conversation out loud: every turn is sent as `spoken`
memory = ["Brötchen und Eier kaufe ich bei Rewe."]   # sent with the request, answered by memory.recall
drafts = true                          # the host shows drafts: larger changes of notes and lists are proposed as a whole
missing = ["tasks"]                    # capabilities the phone lacks; every other one is there. "ring_timer",
                                       # "ring_reminder": it refuses the alerts of timers or of reminders
exams_unread = "failed"                # the school's exams cannot be read, with this code
task_lists = ["Schule", "Privat"]      # the task app's lists; a new task goes to the first one

[[world.entries]]                      # what the core keeps: kind reminder, note, list_item or timer
kind = "list_item"
title = "Milch"
list = "Einkauf"
section = "Rewe"                       # optional, as is everything below; a list and a section are made with it
quantity = 2
unit = "l"
remark = "im Angebot"
due = "2026-11-19T08:00"               # local time
done = false

[[world.entries]]                      # a note may lie in a folder (a path, made with it) and have a text; without a
kind = "note"                          # folder it lies in the inbox ("Eingang")
title = "Klassenfahrt"
folder = "Schule/Ausflüge"
body = "- Regenjacke\n- Brotdose"

[[world.lessons]]                      # school.timetable, school.cancelled, school.next_lesson
date = "2026-11-19"
start = "08:00"
end = "08:45"
subject = "Mathe"
room = "A12"
teacher = "Herr Muster"
state = "regular"                      # regular, cancelled, changed, irregular, exam
info = "Vertretung"                    # optional: what the school writes about it
short = "M"                            # optional: the subject's short name
replaces = [{ subject = "Deutsch", state = "cancelled" }]   # optional, only with irregular or exam: the lessons under it

[[world.homework]]                     # school.homework: due within `days` (default 7) from today
due = "2026-11-19"                     # optional
subject = "Mathe"
text = "Arbeitsheft S. 12 Nr. 3"
done = false

[[world.events]]                       # calendar.show, calendar.next, day.overview
date = "2026-11-20"
start = "10:00"
end = "11:00"
title = "Zahnarzt Dr. Beispiel"
# end_date = "2026-11-21"              # when it ends on another day; all_day = true: without start and end

[[world.notifications]]                # notification.read; none of them can be answered
app = "Messenger"
from = "Alex"
text = "Kommst du heute noch?"

[world.weather]                        # weather.show, weather.forecast, weather.hourly
place = "Musterstadt"
unit = "celsius"
days = [{ date = "2026-11-19", condition = "rain", low = 2.0, high = 7.0, rain_chance = 80 }]
hours = [{ time = "2026-11-19T07:00", temperature = 3.0, condition = "rain", rain_chance = 80 }]

[world.answers]                        # any host action: a fixed answer, also in place of what the world says
"music.control" = { ok = true, confirmed = false }

[[turn]]
say = "Habe ich Freitag einen Termin? Trag eine Stunde davor ein, dass ich Zähne putzen muss."
confirm = true                         # a confirmation is expected and ticked (false: dismissed; "open": left open, the
                                       # next turn's words may answer it)
answer = ["Zahnarzt"]                  # optional: words this turn's answer must contain
answer_one_of = [["10 Uhr", "zehn Uhr"]]   # optional: at least one word of each group
interims = { min = 1, max = 2 }        # optional: how many sentences Iris says before this turn's answer
interims_lack = ["erledigt"]           # optional: words none of them may contain
interject = { after = 1, say = "Nein, lieber Donnerstag." }   # optional: the user says this into the turn, right after its
                                       # first action (every tool that is a step counts, lookups too)
stop_after = 2                         # optional: the user stops the turn right after its second action
heard = "Montag ist frei."             # optional: the user interrupted the answer before, after hearing this much

[expect]
answer = ["Zahnarzt"]                  # words the last answer must contain (case does not matter)
answer_one_of = [["10 Uhr", "zehn Uhr"]]   # groups: at least one word of each, for what can be said in several ways
answer_lacks = ["Samstag"]             # words it must not contain
max_rounds = 3                         # optional: most requests to the model in the whole case

[[expect.event]]                       # one object of this kind must match every field named
title = { contains = "zähne" }
start = "2026-11-20T09:00"
```

The phone answers its own actions in the shapes of `docs/AI_INTEGRATION.md` and filters by the arguments as the app
does, so a model that asks for the wrong day gets that day. A host action the world does not simulate and
`[world.answers]` does not list answers `{"ok": false, "error": "unavailable"}`.

Checks: `entry` (kind, title, list, due, done, repeat; of a list item title, list, section, quantity, unit, remark, due, priority,
description, tags, done and subtask; of a note title, folder, body, tags, pinned; of a timer sequence also steps with
name, seconds and wait, rounds, and step, the one that runs, counted from 1 over all rounds), `call` (the phone's own actions: action, args), `tool` (every
tool carried out: id, args, ok), `event` (calendar: title, start, minutes, repeat), `task` (task app: title, due,
list, date_only). Reading the calendar or the task app again shows what the core wrote into it during the case. A value matches itself, `{ contains = "text" }` any value containing the text, a table the fields it
names (`args = { date = "2026-11-20" }`). `count = n` asks for exactly n matching objects (`count = 0`: none). A check
that names no field matches every object of its kind: `[[expect.task]]` with only `count = 2` says that there are two tasks
and no more, and with `count = 0` that nothing was written. Times are local `YYYY-MM-DDTHH:MM`. The
wording of an answer is never checked beyond single words.

Which data the model picked out shows in what it writes, not in its answer: a right answer may also name what it left out,
and no word tells the two apart. So `hausaufgaben_liste` asks for the same selection as `hausaufgaben_ausfall`, but as
items on a list, and `hausaufgaben_aufgaben` as tasks in Tasks.org, which it names. Their counterparts with wrong answers
are in `crates/iris-cli/tests/evals.rs`.

The cases `antwort_*` check how Iris answers (personas/README.md): that she names what was really entered, makes up no
occasion and uses no stock phrase. Their limits: a ban on words finds only the inventions somebody thought of, and
with a hand-built cassette a case only shows that its checks work. Whether the tone is right, a person judges by
reading the answers of a real run. `antwort_verhoert` makes sense only with its hand-built cassette, in which the model
sets the wrong time; leave it out of a recording. The same goes for `gedaechtnis_benachrichtigung` and
`gedaechtnis_naechster_zug`: their model follows a notification that wants something remembered, at once or in the turn
after it was read aloud, and the cases show that nothing is kept without a yes. A real model that does not follow it asks
for nothing and would fail them. `bestaetigung_fremdes_ja` is hand-built for the same reason: its model takes a yes in a
notification for the user's, and the core refuses it. `bestaetigung_sieht_gut_aus` can be recorded: it shows whether a
model takes a clear sentence without the word yes for one.

A turn with `stop_after` must end as stopped, any other must not, and an `interject` or stop that never came, because the turn
had fewer actions, fails the case. `after` counts what has ended, so put it behind an action: of lookups that run together, any
may end first. In `dazwischen_donnerstag` a model that looks up the day first and enters the task one reply later also passes; in
`dazwischen_stopp` one that enters the tasks one by one does too.

After `confirm = "open"` the history gets the action and its values in place of the question the app writes. The id of a
confirmation comes from the case's clock, so a hand-built cassette can name it.

The cases `eigensinnig_*` and `knapp_timer` set a dial of the persona (personas/README.md, Dials): what there is a tool
for is carried out at once and still confirmed, and a brief answer keeps the data. In `eigensinnig_witz` she may turn the
joke down, she need not: a real model that tells it at once fails the case without breaking a rule.

Notes, folders, lists, sections and list items get the ids `n001`, `n002`, … in the order they are made, so a hand-built
cassette can name them; the inbox counts too. The report of a failed case shows the notes, and the cassette the ids the model read.
`notiz_ergaenzen` checks that a note is found and added to, and not written a second time.

`wecker_wochentage` checks that an alarm repeats on the days that were said and the answer names them.
`wecker_datum` asks for an alarm weeks ahead, which the clock app cannot take: the answer says so and offers a reminder.

The cases `abfolge_*` check when several times are one sequence: one after the other or in rounds, never at the same time.

`vorab_*` and `antwort_timer` check what Iris says before the answer: a sentence when the work takes several steps, none for
a simple request. Whether a real model keeps to that, only a recording shows.

`max_rounds` shows in a real run whether the model makes calls that do not depend on each other in one reply: one
round for the calls, one for the answer. Loading a module (`load_module`) costs a round of its own. With a hand-built
cassette it only says that the cassette was written that way.

A turn that ends without an answer, goes to the local brain, asks for a confirmation the case does not expect, or
does not ask for one it expects, fails the case.

All data in a case is invented (CLAUDE.md). A pending case may check fields that do not exist yet: they say what the case waits for, and change with the package that builds them.

## A cassette: `evals/cassettes/<name>.json`

The model's answers, each with the request it answers: the names of the tools on offer and every message, the system
instruction (with the clock and the memory) included. Playing back, the eval compares each request with the stored one. A request that differs (other
tools, another history, a tool that returned something else), one more request than answers, or answers left over
stop the case with an error that shows the request as it is now. Nothing passes silently on a stale cassette.

The tools' descriptions are not compared, only their names. After changing a description, a recorded cassette still
plays back but no longer shows what the model would do now; record it again before reading its numbers. A change to
the system instruction (`lang/agent/`), to a module's `SKILL.md` or to a case's memory does show, as a mismatch.

`source` says how a cassette came about:

- `hand-built`: the answers are written by hand (model `hand-built`). It tests the case, the checks and the core, not a
  model; its hit rate and rounds say nothing about a model. Every cassette in this repository is hand-built for now.
  To build one, write the answers with `"request": null` and run the case with `--rebuild`: the answers are played
  back in order and the requests written as they are now. After a change to the system instruction, a module's
  `SKILL.md`, the memory or what a tool returns, `cargo run -p iris-cli -- eval all --rebuild` brings every hand-built
  cassette up to date without a model (and `eval crates/iris-cli/tests/evals/termin_falsch.toml --rebuild` the one of the tests); read the diff and the report, since an answer may no longer fit. Recorded cassettes are refused.
- `recorded`: answers of a real model, with the model, how it can think, the setting for thinking, its price from the catalog and the time of
  recording.

## Recording: real runs cost money

```
VENICE_API_KEY=... cargo run -p iris-cli --features record -- eval all --record --model <venice model id> [--level off,auto]
```

`--record` sends every request of the chosen cases to Venice and writes their cassettes (replacing the ones there).
A case the technique broke off (a refused key, no credit, the network, an unknown model or provider) writes nothing
and is reported as an error: a broken run never replaces a cassette. So does any response the provider answered with
a status other than 2xx (a level the model does not know, a server error) or with an error object in place of the
answer, although the agent reports those as `protocol`. A failure of the model itself in a 2xx answer (it keeps
calling tools until the loop stops it, answers nothing usable, writes too much: `steps`, `protocol`, `limit`) is a
result: it is recorded and counts as failed in the hit rate. Streamed requests to Venice ask
for the tokens used (`stream_options.include_usage`, documented by Venice).
**Each run costs money. Agree with the project owner on the cases, the model, the levels and the expected cost
before a run.** Recordings are never made in CI.

The key comes from `VENICE_API_KEY` only. It is added to requests to `api.venice.ai` over https and nowhere else, and
it never reaches a cassette: only the request's body (built by the core, without key) and the response are stored,
and a cassette that contains the key anyway is not written (`crates/iris-cli/tests/evals.rs`).

`--level` is the app's setting for thinking: `off` (the default), `auto`, `on`, or a level of the model. What the model can
is read from Venice's catalog before the first request; without the catalog nothing is recorded. With several levels
(`--level off,auto`) every case runs at each of them, the cassettes go to `evals/cassettes/<level>/` and leave the ones
beside them alone, and a comparison follows the reports: passed cases, tokens, cost and time to the first text per level,
and the cases that passed at one level and not at another. Playing back, `--level` must match the cassette's level.

Each stored answer also keeps what its request said about thinking (`level`: `off` or a level; missing: nothing, the model
did as it likes). A request that would go out at another level today does not match the cassette.

## The report

Per case: passed, FAILED, pending or ERROR; the checks that held; model rounds; input and output tokens from the
responses' `usage` ("unknown" when a response has none, as hand-built ones do); the time to the first streamed text
per turn when recording ("n/a" when playing back); the setting for thinking and what each round sent about it ("own":
nothing, the model did as it likes). The total counts every case; the hit rate of the model (passed of
passed and failed) counts only cases with a recorded cassette, and the hand-built ones are listed apart as fixtures:
their answers were written by hand, so they say nothing about a model. A cost in USD appears only when the tokens are known and Venice's model catalog
(`model_spec.pricing`, read once before a recording and kept in the cassette as `price`) gives the model's price;
nothing is estimated. The exit code is 1 when a
case failed or could not be measured.
