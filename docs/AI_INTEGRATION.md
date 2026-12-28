# The online AI in Iris: what it gets, what it may change

The local network decides what a sentence is. The online AI (Lumo, OpenRouter, a custom server or Venice) is
asked only where it adds something, and it never changes the phone or the user's data on its own: the core
checks every proposal.

## What is worth a paid request (`iris-nlu`, `fallback::worth_cloud`, `fallback::conversation`)

- Where a request goes is the router's decision (mode, difficulty, see below).
- A knowledge question goes to the AI.
- A sentence the network could not place and that is no real question is mostly noise from the speech
  recogniser: Iris asks back locally, which costs nothing.
- Set phrases ("hi", "danke", "wie geht's") keep Iris's own answers; real conversation of four words or more
  ("ich fühle mich heute mies, weil ...") goes to the AI with the memory (setting "Conversations").

## The agent: native tool calling (`iris-agent`, docs/adr/0007)

The router decides per request whether the local brain or a language model answers. The model gets the actions it may
use as native tools (OpenAI `tools`, `tool_choice: auto`); every tool call is checked against the typed arguments before
anything happens, and the result goes back to the model until it answers in text. Android stores the settings and draws
the screens; the core owns the routing, the tools, the checks and the loop. No setting grants a device or network
permission.

### Modes (`router::route`)

| Mode | Where a request goes | Offline | Model failed |
|---|---|---|---|
| `local` | the local brain, nothing goes online | – | – |
| `balanced` | local, unless the request is hard | local | local |
| `ai_first` | the model | local | local |
| `mostly_ai` | the model, except easy single commands | local, the user is told | network: local with notice; else an error |
| `only_ai` | the model | local, the user is told | network: local with notice; else an error |

An answer to an open question of the core stays local in every mode. In `balanced`, "say that again" and "do that again"
(`say_again` and `repeat` in `lang/<code>.toml`) stay local too, with and without a connection, as long as the core spoke
last (`Engine::can_repeat`, reason `repeat`): the model knows a private answer of the phone only as a placeholder. Once
the model has answered or asked, or the app has called `answered_elsewhere`, they go the usual way. **Difficulty** (`router::difficulty`) is judged by
the shape of the request, not its topic: *hard* when it holds several requests, data to look up and combine, a question
about earlier turns (words in `lang/router/<code>.toml`), or something the network does not read as a local action;
*talk* when it is small talk (at most 14 words, at least 75 % sure) or a sentence of nothing but a short answer ("ja",
"ok, danke"; `short` in the same files), which goes where a hard one goes, only without thinking;
*easy* when it is one action of at most 8 words the network is at least 95 % sure of; *normal* in between (at most 14
words, at least 75 %). "Zeig mir, wo ich als Nächstes hin muss" is easy; "Zeig mir meinen Stundenplan für die Woche und ob
ich Hausaufgaben habe" is hard (`specs/router.toml`, tested with the real network).

**Thinking.** One model runs the assistant (`settings.model`; null: the request stays local, reason `no_model`). The
request's difficulty does not pick a model, it picks how much the model thinks (`iris_agent::model::level`). The app
passes on what the provider's catalog says about the model (`thinks`, `levels`) and the user's setting (`thinking`); the
core never guesses from a model's name.

| `thinking` | talk, easy, normal | hard |
|---|---|---|
| `off` | off | off |
| `auto` | off | the model's lowest level except `none`; on, when it has no levels |
| `on` | on | on |
| a level | this level | this level |

"On" means that the request says nothing about thinking and the model does what it does by itself. "Off" sends
`reasoning.enabled: false` and Venice's `disable_thinking`, a level sends `reasoning.effort`. A fixed level the model does
not have is off, and the result names it in `unknown_level` so that the app can say so. For a model that cannot think
nothing is sent, whatever the setting; the same goes for the providers other than Venice. The result carries the level
as `reasoning`; it is missing when nothing was said because the model cannot think.

Thoughts count against the most tokens of an answer (Venice: `max_completion_tokens`). When the app sets none
(`options.max_tokens` 0), an answer gets 2048, and 4096 when the model is to think.

Whether a model's provider keeps prompts is shown by the app from the catalog; it does not change where a request goes.
Venice end-to-end encrypted models are refused: they have no native tool calls.

Settings of an earlier version (`tier`, `models`, `private_only`, a model's `private`, `options.reasoning`) fail the
request with `protocol`; they are not ignored.

### What the model gets

The system prompt (the persona pack first, `personas/README.md`: who Iris is, how she speaks, the steps of its dials
and how she addresses the user; then the fixed rules that hold for every pack and the technical rules, both of
`lang/agent/<code>.toml`: weekday, date, time, zone, how to use the tools; then the
guidance of the modules on offer, below), the memory the app sends (at most 8 KiB, only what the user let Iris keep and
only with the memory setting on), the latest user and assistant texts the app sends (at most 12
and 4,000 tokens, "Room for the conversation" below), the sentence, the tools on
offer and **the results of the tools it called**: what a skill did, as data ("What the core's skills return" below), and
what a reading action of the phone returned (a timetable, notifications). That is the change to contract v2, where the
planner never saw what a step returned: a request like "Stundenplan und Hausaufgaben" cannot be answered otherwise. The
app decides what a reading action returns (`Phone::call`) and keeps masking what it knows to be private.

**Who speaks** is the user's choice. `personas(lang)` gives the app every persona pack with its dials for the menu, also
those the user imported (`persona_check`, `personas_load`; personas/README.md, "Importing"), and a
request says what was chosen: `"persona":{"id":"iris","address":"formal","dials":{"humor":2}}`, where a step is counted
from 0. Without the field, and for each part that is missing, the default holds. **A choice never stops a turn:** a pack,
a dial or a step that does not exist (any more) falls back on its default, and the result says so:
`"persona_fallback":[{"what":"step","id":"humor"}]`, with `what` one of `persona`, `address`, `dial`, `step`. When the
pack itself is gone, the standard one speaks with its own defaults and only `persona` is named. Where no
character speaks (`kind` `local`), nothing is named, so a missing field does not say that the choice is valid.
`agent_confirm` goes on as the character that asked; a yes in words is a new `agent_turn` and answered by the one it
names. The choice changes the wording only: what needs a yes and what the arguments may be is decided in the code.

**Which tools are sent** (`iris_agent::select`). Of the actions the phone can carry out now
(`Engine::available_actions`), a request sends the base modules (`base = true` in module.toml: memory, entry), the
modules of the local network's three likeliest labels (at least 5 % each), the module of the previous request's best
label, and `load_module`, whose description lists every other module with its verbs ("weather (show, forecast,
hourly)"). A `load_module` call adds those tools for the rest of the turn and costs one round. A call of an available
tool that was not sent is checked and carried out like any other, so a guess of the network never forbids anything.
Measured with `crates/iris-agent/examples/tool_tokens.rs` and `scripts/count-tokens.py` on twelve example requests:
system prompt and tools went from 10 357 to 1 542 input tokens on average (o200k_base; Qwen2.5: 10 872 to 1 650).

**A module's guidance** (`iris_agent::guidance`, the text of `modules/<id>/SKILL.md`, rules for writing it in
`modules/README.md`) says how its tools work together. The model gets it with the module's tools and once: for the
modules offered from the start in the system instruction, after the rules and before the memory, one paragraph per module
with its id in front; for a module it loads, in the result of that call:
`{"ok":true,"tools":["school_homework", …],"guidance":{"school":"…"}}`. The instruction does not change during a turn. A
module without guidance adds nothing, one whose actions the phone cannot carry out now is not on offer and brings none.
In the instruction all guidance together has at most 800 tokens (one per three bytes): the likeliest modules come first,
and from the first that has no room on the rest is left out. The answer of `agent_turn` and `agent_confirm` then lists
those modules in `guidance_left_out`, for the app's log; otherwise the field is missing. Today `list` (290 tokens by
that count), `note` (268), `school` (178), `reminder` (137) and `day` (68) have guidance. Only a request for which notes,
lists and school are all likely leaves the least likely ones out.

### Names the model does not read (`iris_agent`, `veil.rs`)

An app that sends `"privacy": {"contacts": [...], "places": [...]}` with `agent_turn` has these names replaced by
placeholders before a request leaves: `[Kontakt 1]`, `[Ort 1]`, `[Nummer 1]`, numbered by first appearance, the words in
`lang/agent/<code>.toml`, `[privacy]`. Without the field nothing is replaced and the body is the same as before. A field
it does not know ends the turn with `protocol`, so a misspelt one sends nothing.

**This is a little care, no anonymisation.** It hides only what the phone names. A name the phone does not know goes
out, and the words around a placeholder can still tell who is meant.

- **Replaced:** the names, and their parts of at least 3 characters, the longest first, at word ends, whatever the case
  ("Annas" becomes `[Kontakt 1]s`); without the phone's help, phone numbers (at least 7 digits), mail addresses and IBANs,
  all as `[Nummer n]`. Dates and times stay. Not replaced: parts that name nobody ("von", `small` in the language file)
  and names without a letter.
- **Spelling** (`veil/spelling.rs`): the kind of apostrophe ("O'Neil", "O’Neil") and how an accent is stored never count.
  "ß" is also "ss", and "ä", "ö", "ü" are also "ae", "oe", "ue", so "Gross" is the contact "Groß". Such a word is hidden
  only when it has a capital letter or the name has several words: with a contact "Weiss", "ich weiß" stays, "Weiß" at the
  beginning of a sentence does not.
- **Still goes out:** other spellings ("Karlheinz" for "Karl-Heinz", "Muller"), one word in small letters that differs in
  ß or umlaut ("ruf gross an"), phone numbers with dots or narrow spaces, and numbers in words.
- **Where:** the sentence, the history, the memory, the open confirmations and the tool results, in JSON only the text
  values. **Not** in the results of modules with `plain_results = true` (`calendar`, `day`, `list`, `reminder`, `school`,
  `task`): they go out in clear text with every name in them. The instruction itself is not changed; a rule about placeholders follows it.
- **Everything else is clear text.** The answer, its stream and the arguments of tool calls are turned back before
  anything reads them; skills, `Phone`, questions, `done` and the store never see a placeholder. So a research question
  reaches the research service with the real name. What stands behind a placeholder is
  kept with its turn, also while that waits for a yes, and numbered anew in the next.
- **Letter by letter:** what comes back is exactly what was hidden. "Anna" and "anna" therefore have two placeholders, and
  so have "Anna" and "Anna Müller": the model does not know that they are one person.
- **A placeholder nobody handed out** in a tool call, a misspelt one or one in another language (`[Contact 1]`), refuses the call with `unknown_placeholder`, so it
  is never stored. In an answer it stays as the model wrote it.
- **The stream** holds back an open `[` until it is clear whether a placeholder follows.

### Room for results (`iris_agent`, `budget.rs`, `cut.rs`, `agent/room.rs`)

Tool results go along with every later round of a turn, so they have a budget, by the estimate of one token per three
bytes: 2,000 tokens for one result and 8,000 for all of a turn. A later result gets what is left, but never less than 200,
so that `ok`, `error` and the other short values always get through. What fits is sent exactly as it was returned. The
app (`done`) always gets the whole result.

A result that is too large stays a JSON object, and says beside each field what is missing:

| Field | Meaning |
|---|---|
| `events_left_out` | so many entries are missing at the end of `events`. An entry is never cut, unless it alone is larger than 4,000 bytes |
| `events_total` | how many entries there are, with those a skill left out itself (`more`) |
| `text_cut: true` | `text` ends early, after a word; or it is missing altogether |
| `cut: true` | the object has very many values, and some are missing |
| `load_more` | the id with which the model reads on, such as `calendar_show_1` |

A list without room is missing, with its two numbers in its place; it is never empty, which would mean "nothing found".
Short values come first, then the other fields from the smallest to the largest.

The core answers `load_more(id)` itself with the next part: `{"ok": true, ...}` with the same fields. The tool is on offer
only while something is left to read; its description (`lang/agent/<code>.toml`) also says how to speak of a cut
result, so other requests do not pay for it. A call counts as one of the 8 of its answer, is no action (it is not in
`done`) and counts as a result the model has read (`informed`). Errors: `no_room` (the turn's budget is used up),
`not_found` (no such id in this turn), `too_long` (what is left cannot be shown), `invalid`. The rest hides names as its
beginning did, and a phone number is not cut in two, since its halves would no longer be recognised. What
`load_module` brings is not cut and does not count.

### What the app hears during a turn (`iris_agent`, `events.rs`, `say.rs`)

`Phone::agent_event` gets one JSON object at a time, in order: `seq` counts from 1, `turn` is the app's own name for the
call of `agent_turn` or `agent_confirm`, so the app can tell late events of an earlier call apart.

| `kind` | Fields | When |
|---|---|---|
| `say` | `id`, `text` (all of it so far), `state`: `open`, then `interim`, `answer` or `dropped` | The model writes for the user |
| `step` | `id`, `action`, `word`, `state`: `started`, then `finished` with `ok` and perhaps `error` | An action is carried out |

- **A sentence before the answer** (`interim`) is text beside tool calls, or what the model says with the tool `say`
  (`text`, at most 300 characters), which is always on offer. It stays: nothing replaces it, and it is neither in the
  answer nor in the history of the next request. The model sees it while the turn lasts.
- **At most four of them in a turn,** both ways counted together. After that `say` returns `too_many` and shows nothing. Text beside
  calls was already shown while it was written, so it counts but is never taken back. `say` takes none of the 8 calls of an
  answer, is not in `done` and is no `step`. When to use it is in the rules of `lang/agent/<code>.toml`.
- `dropped`: the text broke off (no connection, stopped). It is no answer.
- After a stop the steps that still run are `finished` at once with the error `stopped`, and no later one is reported.
- Text that may still be a thought of the model is reported only when it turns out to be the answer.
- `word` says in a word or two, in the language of the request, what Iris works on ("Homework"): `[steps]` in
  `modules/<id>/lang/<code>.toml`. A step names neither its arguments nor its result. Refused calls, `load_module`,
  `load_more` and what waits for a yes are no steps.
- How a turn ends (`answer`, `confirm`, `failed`) is what the call returns, not an event. `expects_reply` of an answer is
  true when it ends with a question mark: the app may open the microphone again, nothing more.

### Speaking into a turn, and "Stopp" (`iris_agent::Inbox`, `inbox.rs`, `agent/spoken.rs`)

While `agent_turn` or `agent_confirm` runs, the app reaches it by the name it gave the call. Both functions may be called at
any time and never wait.

**`agent_interject(turn, text) -> Interjection`.** `Taken`: the sentence belongs to the turn and is answered in it. `Refused`: the app
sends it as a request of its own; the turn has not begun, is over or was stopped, five sentences wait already, or it has more than
8 KiB. The core decides under one lock whether a sentence still comes in or the turn ends, so none is lost and none is
answered twice.

- The model reads it as a message of the user before its next reply, after all results.
- An answer that was just written becomes a sentence before the answer (`interim`), and the turn goes on. So does a
  question for a yes: it is not asked, the model hears of the sentence first.
- **Actions of the same reply that have not begun are not carried out any more**, only lookups are, so that "no, don't"
  still works. The model gets `interrupted` for them and calls them again if the user still wants them. What the code means is
  told beside the first one (`[interject]` in `lang/agent/<code>.toml`), about 40 tokens; a turn nobody speaks into pays
  nothing.
- The 6 rounds begin anew after every sentence, 18 are the most in a turn.
- It counts as a new message of the user for open confirmations too: the next reply, and no other, may decide one. Asked
  last is none of them any more, so "ja, lösch die Notiz" works and a mere "ja" is asked about.
- Router, model, thinking and the step for undo stay those of the turn.
- When the turn fails, `unheard` has the sentences the model has neither answered in words nor changed anything for; a
  lookup alone is no answer. The app sends them again. After a sentence `fallback` is always `error`: the phone does not
  answer in the model's place, for it would carry out what the sentence may have taken back.
- A sentence that comes while the answer of the 18th round is written goes to `unheard`; the answer stands.

**`agent_stop(turn) -> bool`.** It also holds for a call that still waits for another one, and then even one the phone would have answered ends as `stopped`. An action that changes something is finished, and nothing begins after it, neither on the
phone nor in the core. Nobody waits for lookups any more, and the request to the model ends (`HttpSink::chunk` is false; one
that has brought nothing yet the app breaks off). The result is `stopped`:

- Nothing was changed: no further request, no `text`.
- Otherwise the model is asked once more, without tools, to say what is done and what is not: `text`. It is missing when that
  fails or the user stops again. `done` has every action that was carried out.
- A stop takes nothing back; "undo" afterwards takes back the whole turn. It agrees to nothing: open confirmations stay open,
  and one that was ticked but not begun is open again, without the tick.
- A sentence of nothing but a word that stops ("Stopp", "hör auf"; `stop` in `[interject]`) is a stop. The app hears that by
  `Stops` and does what it does for `agent_stop`. What anything else means ("lass das mit dem Wecker") is up to the model.

### A conversation out loud (`iris_agent`, `conversation.rs`)

For a conversation without hands, in which the user talks and Iris reads her answers aloud.

**`spoken` of `agent_turn`.** True while the conversation runs. The instruction then gets `rules` of `[conversation]`
(`lang/agent/<code>.toml`): answer briefly and the way one speaks, ask one thing at a time and offer as a question, say a short sentence before
looking something up, and answer only what was meant for Iris, because the microphone picks up others. About 300
estimated tokens. Whether a real model keeps to it only a recorded run shows.

**`agent_heard(text, lang, said) -> Heard`** judges what the user said while Iris spoke, or right after it. `said`: what
she has read aloud of the current answer, or all of her last one. No network, no model, and it never waits.

| `Heard` | What it was | What the app does |
|---|---|---|
| `Reaction` | only words of a listener (`reactions`: "mhm", "okay"), or no word | sends nothing, reads on |
| `Stop` | only words that stop (`stop` in `[interject]`) | falls silent; `agent_stop` when a turn runs |
| `Sentence` | anything else | `agent_interject` while a turn runs, else `agent_turn` |

A word is **never** a `Reaction` while something is asked: an open confirmation that is `asked` (Iris's last question), a
question of a skill, or a question mark anywhere in `said`. "Ja" then answers it. A confirmation that is not `asked` any
more does not count: a bare word cannot agree to it, and a draft would otherwise turn every "mhm" into a request for days.

**The core does not know how far a question was read aloud.** A "ja" heard while the question is still being read is a
`Sentence` too, and the app must not send it as an answer: a yes counts only once the question was read to its end.

**The place an answer was interrupted.** When Iris falls silent before the end of an answer, the app says how far it was
heard: `History.apply` with `{"do":"interrupted","place":<the answer>,"heard":"<what was read aloud>"}`, or `heard` on the
answer in `history`. `heard` is the start of the answer's text; only its letters and digits are counted, so marks a voice
leaves out (`**`, emojis, line breaks) do not move the cut. The model then reads the answer up to there, to the last whole word, and `cut` of `[conversation]`
in place of the rest, so that "no, later" refers to what the user heard. The chat keeps the whole answer. Call it after
`answered`, which gives the place.

### Room for the conversation (`iris_agent`, `history.rs`)

Of the earlier texts, the latest exchanges go along, each whole with its question and its answer: at most 12
messages and 4,000 estimated tokens. The size counts as it is in the request, where a quotation mark or a line break takes
two bytes: together with the largest results of a turn it has to stay below 128 KiB. Whoever has them can always send all.

The very last exchange goes along even when it alone is too large, because "shorter, please" means nothing without it. Its
long texts are then cut after a word and end in "…". An answer that no longer goes along does not count for `informed`.

### The kept conversation (`iris-ffi`, `History`)

The conversations (docs/adr/0009, decision 8) live in `history.db`, which only the core opens. The app holds a `History`,
hands it to the assistant with `IrisCore.set_history`, and says what was said. The JSON of `apply` and `query` is
documented on these functions in `crates/iris-ffi/src/history.rs`.

1. `asked` before anything is done with a sentence: what the person said, and the provider it may go to. It answers the
   message's `place`.
2. `agent_turn` with `said: <place>`: the core reads what was said before in that conversation, and notes the provider.
   The `history` of the request is not used then.
3. `answered` with that place, when the answer is shown.

What the model is told of a kept conversation:

- A question counts from when it is answered. One whose answer failed, or never came, is read by no model.
- `local: true` on an answer keeps the whole line on the phone, the question too. The app decides that: it knows what its
  answers hold.
- Of an answer the phone gave (`by: phone`) the model reads which action it was, never the text.
- A conversation held with one provider is not told to another. `asked` begins a new one for another provider, and after
  30 minutes without a word. If a line reaches another provider all the same, because the settings changed in between, its
  answer is kept as `local`: `agent_turn` remembers the message, and `answered` takes the `provider` of the result, which
  also covers a yes that was ticked after the change.
- `marks` are the app's names for what an answer holds; a result of `agent_turn` gives back those of the answers that were
  read for the request (`history_marks`), which may be more than the budget sends.

Before the app deletes, it closes the open confirmations: a yes would otherwise send what was said before once more.
Without "keep what is said", the app opens `History.in_memory()` instead of a file.

A turn that ended as `stopped` is answered like any other: what the app shows for it says what was done and what was not,
and the next request should know that.

A sentence spoken into a running turn (`agent_interject`) is kept with `asked` and `into`, the place of the turn's
question. It is read with that question, between it and the answer.

Not yet: beginning a conversation on request, news of changes, and the data of cards is not kept, so an earlier answer comes back as text. Topics follow with package J6a3.

### What a turn took (`usage`, `iris_agent`, `usage.rs`)

Every result of `agent_turn` and `agent_confirm` has `usage`, also a failed one:

| Field | Meaning |
|---|---|
| `rounds` | how often the model was asked; 0 when it was not, as for `local` |
| `input`, `output` | tokens the provider counted, added up over the rounds |
| `cached` | how many tokens of `input` came from the provider's cache |
| `cost_usd` | the price in dollars, when the provider names it. The core works out none |
| `unknown_rounds` | rounds without numbers, such as one that was broken off. They are in none of the sums |
| `parts` | estimated tokens (three bytes each, more than the provider counts) of `character`, `guidance`, `memory`, `history`, `tools`, `results` and `other`, added up over all rounds |

**A number nobody named is missing and never 0.** `cached` and `cost_usd` are also missing when one of the counted rounds
lacks them, because the sum would be too low. The rounds before a question stand in the result with the question and not
again in that of the answer, so the app adds up all results of a turn.

Venice sends the numbers at the end of a stream because the core asks for them (`stream_options.include_usage`), and
documents the price as `cost: {usd, diem}` beside `usage`; whether a stream has it too is not checked yet. With a part paid
in DIEM there is no `cost_usd`. OpenRouter always sends `usage`, with the price in credits of one dollar each. A server of
the user's own is not asked for numbers in a stream, since it may not know the option; what it sends is read. The requests
of the research tool are not in here.

### The loop (`Agent`)

1. The model answers with tool calls or text, at most 6 rounds per request (more when the user speaks into it, see above). The first 8 calls of an answer are carried
   out; each further one comes back as `too_many_calls`, and the model can make it again in the next round. An answer
   with more than 32 calls ends the turn (`limit`). Every answer is
   streamed (`stream: true`, `Http::stream`): `Phone::agent_event` gets the text written so far, whole each time and
   without the model's thinking ("What the app hears during a turn"), so the app shows the answer as it comes (`iris_agent::stream`). On a server of the user's
   own a model may begin inside a thought without saying so; its text is held back until that is clear, so after
   a start of the app the first answer to the user's words and the first one after tools come in one piece
   (`iris_agent::thinking`). Tool calls are put
   together from their pieces and checked only once complete. A server that ignores `stream` answers with plain JSON,
   which is read the same way. A call without an id, or with the id of an earlier call of the answer, gets one of its
   own.
2. Each call is checked (`Registry::check_call`): a tool of an action the phone can carry out now, a JSON object of at
   most 8 KiB (measured as compact JSON; a text over 32 KiB is not parsed), no unknown or missing argument, every value
   in its type and range, a moment more than a minute ahead of the turn's clock. A call that fails the check is not
   carried out; the model gets `{"ok":false,"error":"<code>"}` and may correct it. Where one value is at fault, `at`
   names it, so the model need not guess or send everything again: `{"ok":false,"error":"choice","at":"items[14].unit"}`
   for a field of the fifteenth entry, `"at":"seconds"` for an argument.
3. A tool whose risk is `send`, `delete` or `pay` (or that is marked `confirm`) waits for the user: `agent_turn` answers
   `confirm`, the app asks, and the user ticks (`agent_confirm(id, true)`), dismisses it (a no tells the model
   `declined`) or says something ("Open confirmations" below).
   The skill does not ask a second time (`Cx::confirmed`).
   **After a result the model has read, `memory.remember` waits too** (`confirm_after_results` in module.toml). What it
   keeps goes with every later request, and the wish may come from a notification or a research answer instead of the
   user. The question carries the literal `fact`, its `risk` stays `act`. Every result of this turn counts, whichever
   tool it came from, and so does the answer to a call that was looked up but could not be asked about (its `choices`
   can quote a notification). What does not count: the results of calls in the same answer, which the model had not read
   yet; a call the check refused; a no; `load_module`. So "Merk dir …" alone runs without a question. A yes to another
   action changes nothing about this. `Phone::prepare` can add a question, never take this one away. The result
   of `memory.remember` itself does not count, so several wishes in a row run without a question.
   **The same holds over several turns** (`informed`). Iris may repeat what she looked up, and her answer then stands in
   the history. So the result of `agent_turn` and `agent_confirm` says whether the model had read a result in this turn or
   the turn began with such an answer: `"informed": true`. The app keeps it with the answer and gives it
   back: `{"role":"assistant","content":"…","informed":true}`. **A question (`confirm`) has its own `informed`**, for the
   line the app writes from its `args`: true also when `args` say something the core looked up, such as the name a sender
   chose, or when something was read before it in the same answer. The answer after a no can be `false` again; the
   question keeps its `true`. **A missing field counts as true**: an answer of the phone,
   of another model or of an older app may quote anybody. Only `false` says that it does not. Only the messages that go to
   the model count (the last 12). The field itself does not go to the model. Words of others that the user puts into the
   own message count as the user's.
   **It is looked up first, then asked** (`Executor::prepare`: `Engine::resolve` and `Skill::resolve` in the core,
   `Phone::prepare` on the phone). "Sam" can be a part
   of "Samira", so the model's word is not what the user is asked about. When exactly one thing fits, `args` in the
   `confirm` answer carry its real name in place of the model's word, and what tells it from others; when nothing or
   several things fit, the model gets `not_found` or `ambiguous` at once and nobody is asked:

   | Action | `args` in the question |
   |---|---|
   | `notification.reply` | `message`, `from`: the real sender, `app` |
   | `reminder.delete` | `title`: the real one, `at`, `repeat?`, `days?` |
   | `reminder.clear` | `count`; none there: `deleted: 0` without a question |
   | `note.delete` | `title`, `folder?`: its path, `text?`: how it begins |
   | `note.delete_folder` | `folder`: the real path, `notes`: how many are in it at any depth, `folders?`: how many lie below it, `stays?`: it is the inbox, and only what it holds goes |
   | `tag.delete` | `tags`: the real names, `used`: `[{tag, notes?, items?}]`, on how much each one is |
   | `list.delete` | `list`: its real name, `count` with the items that are ticked off, because they go too, `sections?`: how many |
   | `list.delete_section` | `list`, `section`: the real names, `items_stay`: how many items stay on the list without it |
   | `list.delete_items` | `count` with everything below the items, `items`: the first ten titles, `more?`, `list?`, `section?`; nothing there: `deleted: 0` without a question |
   | `alarm.dismiss` | `time?`, `at?`: when it rings, if the phone tells; while something rings `ringing: true` with `next?`, `other_app?`, `app_unknown?` instead of `at` |

   After the yes the action is carried out on exactly this thing, by its full key, which stays in the core
   (`Checked::target`). When it is gone, has another name or sender, or (for an alarm) is not as it was at the question,
   the result is `not_found` and nothing is sent or deleted. Something new that fits the name better changes nothing. A
   note, a folder, a tag and a list must also be as they were at the question (the text of the note, everything in the
   folder or on the list, how much has the tag): otherwise the result is `changed`, nothing is deleted, and the model calls
   again, which asks anew. Of several items those go that are still as they were; what was added since then stays, and
   `changed_meanwhile` counts the ones that stayed (`crates/iris-ffi/tests/agent_targets_lists.rs`). What an action of
   the phone (`call.start`, `memory.forget`, `anime.progress`, `anime.status`, a favorite marked "ask first") is about only
   the phone knows, so it says so before the question ("Before the question" below), and the app still keeps the yes to its
   target ("Only what was confirmed" below).

   **An alarm** is known to Iris only by when it rings: the phone names the next one of all apps and no other, and the
   clock app takes two requests, "the next one" and "the one at this time". When the alarm of today is already off, both
   take the one of the next day. `Phone::alarm_state` therefore tells three things of one moment: `next`, whose it is
   (`next_app`) and whether something rings. The yes counts only when they are as they were at the question; otherwise
   nothing is dismissed and the result is `not_found`. Rather an alarm too many than one too few. The offline dialog
   follows the same rule (`alarm/dismiss.rs`).
   - *Nothing rings.* The question has `at` when the phone told it: for the next alarm, and for a named `time` when the
     next alarm of the clock app has exactly that time. For any other named time it has no day, and the next time the
     clock shows it counts as its moment. An alarm named with `at` must still be the next one of the clock app at the yes:
     when it was turned off by hand, the phone names another one or none, and nothing is dismissed. When the moment has come by the yes, the alarm may be ringing or already be
     turned off by hand, and Iris cannot tell which.
   - *Something rings* (`ringing: true`). Then that is meant. But the sound does not say what makes it, a timer of the
     clock app sounds the same, and there is no request for the ringing one alone. So the question must also say what else
     it could hit: the one at `next`; without `next` but with `other_app`, `app_unknown` or `hidden_by_timer`, the next one of the clock
     app, whose time is not known; with `time` and no `next`, the next one at that time. With none of them the first
     sentence is enough. When it has stopped by the yes, the result has `ringing_stopped: true`.
   - *A timer or reminder of Iris is the phone's next alarm* (`hidden`; Android up to 11, later only with restricted battery
     use). The phone then tells of no alarm after it, which is not the same as none. A named `time` is asked about, without a
     day; without one there is nothing to ask about.
   - *Nobody is asked* when the phone names no alarm and nothing rings, or when the next alarm is not surely the clock
     app's and no time was named, or when it is another app's and has the named time.

   What is left: an alarm that only vibrates is not noticed. When something else rings at the question and at the yes,
   the request takes what the question named as the other possibility.
4. A core action runs its skill with the checked values (`Engine::execute`, **never a sentence to read again**); an action
   of the phone goes to `Phone::call(action, args, consent)`. A skill that asks a question inside the loop has its question
   dropped; the model gets a code with what the question is about (`ambiguous` with `choices`) and asks the user in its
   answer.
5. **Several calls in one answer.** They are carried out in their order, and each has exactly one result, in that order,
   before the model is asked again. Lookups that follow each other directly (actions of the phone with risk `read` that
   need no yes) run at the same time, at most four; every other call is a border: what stands before it is finished
   first, what stands behind it waits. An error or a no concerns only its own call, the others go on. Each call that
   needs a yes is asked about by itself. Once the user says something else instead of ticking, the calls behind the
   question are not carried out any more; the model reads them as `not_run` and makes them again if they are still wanted.
6. The model's text is the answer; the replies of the skills to what worked (with their cards) go to the app. `done` lists
   what was carried out, `[{"id","risk","args","result"}]`; by `risk` the app tells a lookup (`read`) from a change.

**Permissions and confirmations stay.** Android's runtime permissions are checked by the same device code as for a
spoken request. A calendar entry, a reply to a notification, dismissing an alarm and deleting are confirmed by the user
before they happen.

#### Open confirmations (`iris_agent::Desk`, `crates/iris-agent/src/confirm`)

A question stays open when the user goes on talking. Every result of `agent_turn`, `agent_confirm` and `agent_cancel`
has it in `open`, and `agent_open` gives the same list when the app needs it:

```json
{"id": "mwm4pb40", "action": "notification.reply", "args": {"message": "Bin gleich da.", "from": "Sam", "app": "Messenger"},
 "risk": "send", "asked": true, "opened_at": 1795006800000, "yes_text": "Ja, an Sam senden"}
```

`args` are the checked arguments with the real names, never words of the model, and exactly what is carried out. `asked`:
Iris's last words were this question; the start of any request makes it false. `yes_text` is a sentence that agrees; the
app shows it as it is. `needs_named`: the user agreed, but not in words that name the action. `confirmed`: ticked, and
carried out as soon as the running turn ends. `consent`: see "Before the question".

**In words.** While something is open, every request goes to the model (router reason `open_confirmation`; except in local
mode, offline, or when a skill of the core waits for its answer). The instruction then ends with what is open, and there
is one more tool, `confirm_decide(id, decision, named?)` with `yes`, `no` or `change`. It is no action of a module. The
model judges what the sentence means, the core whether that may count:

- Only in the first reply to a message of the user. Later the model has read results, and a notification may say "yes":
  `too_late`. An unknown `id` is `not_found`, a ticked one `already_confirmed`.
- A yes counts for the question that was `asked`. Otherwise the user's own sentence must name the action, and fit no
  other open one.
- `send`, `delete` and `pay` need a yes that names the action even then: the model says so in `named`, and the core finds a
  word for the action in the sentence, for `send` also who gets it. "Sieht gut aus" is enough for a calendar entry and not
  for deleting. The tick needs no words. While an imported character speaks (personas/README.md, "Importing"), this goes
  for every action, and for its questions also after the user has gone on to another character: its text may tell the
  model to take anything for a yes. An action without words of its own takes the general ones (`any` in
  `lang/confirm/<code>.toml`), and only as an answer to what was `asked`.
- A sentence with a condition or a doubt ("wenn", "vielleicht") carries out nothing.
- For `send`, `delete`, `pay` and the consent to an online service, neither does a sentence with a word that says no or not
  now ("nein", "nicht", "statt", "erst"), whatever the model makes of it. "Nicht mehr" in a part of the sentence that only
  gives the reason is no such word:
  "Ja, lösch sie, die brauche ich nicht mehr" deletes.
- When a yes does not count, the turn ends with the same question again (`confirm`, same `id` and `opened_at`).
- `no` and `change` close it. After `change` the model calls the action anew, which asks anew with a new `id`.
- No decision: it stays open, and the turn is like any other.

Which risk needs which yes, and how long a question counts, is in `crates/iris-agent/data/confirm.toml`; the words for
the model, the doubts and the words that say no in `lang/confirm/<code>.toml`; the words and the `yes_text` of an action
in its module (`[confirm]`, `modules/README.md`).

**Ten minutes** after it was asked first, neither a sentence nor the tick carries it out (`expired`), by the phone's clock;
also when that clock went back. Asking again gives no more time. The model reads once that it expired and can ask anew,
with a target looked up afresh.

**One at a time.** A new question closes the one before, unless that was ticked, and the model reads that it was closed
(`closed`). After a restart of the app nothing is open, except for a draft ("Drafts" below).

**While a turn runs.** The tick counts at once, with its time, and is carried out right after the running turn, before the
next sentence, and once: whoever carries an action out takes it off the list first. A dismissal closes it at once. A
second tick is `not_found`, a no after the tick `already_confirmed`. So the app may call `agent_confirm`,
`agent_cancel` and `agent_open` while `agent_turn` runs; the last two never wait. When nothing happened the result is
`{"kind":"failed","error":"not_found"|"expired"|"already_confirmed","open":[…]}`, without `fallback`.

A question that may hold words of others (its `args` say something that was looked up, or something was read before it)
makes a turn count as one after a result as long as it is open, whatever the history says.

One open question costs about 400 input tokens in German (o200k_base: 203 for the instruction, 141 for the tool, about 50 for
the entry; English 169 and 132). With nothing open it costs none.

#### Drafts (`iris_agent::Drafts`, `crates/iris-ffi/src/agent/drafts.rs`)

A larger change of the notes and lists is built in a draft, and the user is asked about all of it at once. How a draft works and what
begins one is in `crates/iris-store/DRAFTS.md`. The app says with `IrisCore.show_drafts(lang)` that it shows them; without
that everything is changed at once, and the tools that only make sense in a draft are not on offer.

- **In the draft.** Once a turn has begun one, every look and every change of its tools in the notes and lists goes there, and the result
  of a change says `"preview": true`. What the turn had changed at once before goes into the draft too, so at the end `done`
  marks that as well and `replies` has no cards for it. A call that asks for a yes of its own is refused with
  `draft_confirming`; a deletion with `preview = true` in its module needs none, the question about the draft names it.
  Everything else, such as a timer, runs at once. `entry.undo` is refused with `draft_open` while a draft
  is being built. A call that is refused begins no draft.
- **The end of the turn.** With an answer the draft is finished and becomes a question in `open`. The result is `answer`, not
  `confirm`: the model's text is what Iris says about it. Without an answer (an error, the limits, a stop, an exception of the app)
  the draft is given up and what the turn had changed before it comes back: the result has
  `"abandoned": {"back": [{"kind","title"}], "missing": [...]}`; `missing` is what the user has changed since. After a stop `done` leaves out what was only in the draft, and there is
  no `text`. A draft that
  would leave everything as it is asks nothing.

- **The preview.** The question carries `draft: {id, revision}`. The rows are read with `Workspace.query`:
  `{"get":"draft","draft":id}` and, when the person opens a row, `{"get":"draft_text",…}`; the shapes are documented at
  `Workspace.query`. `revision` in the answer says whether it is still the one that was asked about. What a yes could not
  land comes with the answer of the yes (`rows`), not with the preview.

```json
{"id": "mwm4pb40", "action": "entry.draft", "risk": "delete", "asked": true, "opened_at": 1795006800000,
 "args": {"counts": {"note": {"moved": 5, "removed": 1}}, "deleted": ["Alte Liste"], "done": ["timer.set"]},
 "draft": {"id": "…", "revision": 1, "step": "…"}, "spoken": "5 Notizen verschoben, 1 Notiz gelöscht: Alte Liste",
 "yes_text": "Ja, 1 Notiz löschen"}
```

- **What it says.** `spoken` is the question in short, `args` the same as data (also `loses_text` and `merged`; at most ten titles
  each), all counted in the draft and nothing taken from the model. `done` names what the same turn has carried out already.
  `risk` is `delete` when text of the user goes, also when a note is only emptied, else `act`. The entry in `done` of a yes
  or no has the same `risk`.
- **While it is built** the host shows its notes and lists as they were, with a hint: `{"get":"about"}` answers `draft`
  (`building`, `waiting` or null), and the workspace listener hears `["draft"]` whenever that changes. `step` in the question
  is what `Workspace.undo` takes back after a yes, however many requests came after it.
- **The yes** is the tick, or words as for any question: with `delete` they must name the deletion. It never expires, but words
  count only while the question is what Iris `asked` last. Exactly the `revision` shown is carried out. The result is
  `{"ok": true, "draft": "kept"}`, and the whole turn is what `entry.undo` takes back next.
- **Something is in the way** (`draft_conflicts` with `rows`): nothing is changed and the draft goes on waiting, with a new
  question that has not been `asked`.
- **The no** discards all of it. `{"ok": true, "draft": "discarded", "undone": [{"kind","title"}]}`: `undone` is what the turn
  had changed at once before the draft, which goes too. `agent_cancel` does the same and has it in `result`.
- **Something else is wanted** (`change`): the turn goes on in the same draft, and its end asks anew with a new `id` and
  `revision`. When it fails before it has changed anything, the draft waits as it was; later it is given up.
- **On the screen.** No turn waits for the tick, so no model is asked: the result of `agent_confirm` is
  `{"kind": "decided", "done": [{"id": "entry.draft", …}]}`.
- **Without the model** (`set_http` has not been called) a yes or no is `not_found`, and the question stays open.
- **Local mode.** A waiting draft sends every request to the model only while it is what Iris asked last, or for as long as
  another question would count.
- **After a restart** the draft is still there. `show_drafts` puts the question back, with a new `id` and not `asked`.
- **Beside it** other requests go on as always, with questions of their own. Only a second draft is refused (`draft_exists`)
  until the user has decided.

**Dismissing a question of the local brain.** `Engine::cancel_question` drops the open question and nothing else: running timers and
existing entries stay, and nothing is created from the half-finished request.

#### The actions (108)

Each action belongs to a feature module (`modules/<id>/`, format in `modules/README.md`); the table is the sum of
all modules. `exec` is the skill that carries it out; `engine`: the engine itself (undo); `host`: the app carries it out with its checked values (`Phone::call`). Needs:
capabilities the host must report (`Phone.has_capability`). Risk: `read`, `act`, `send`, `delete`, `pay`; the last three
wait for the user, and so does an action marked "(asks)", one marked "(asks after a result)" as said in "The loop", and a favorite the user marked "ask first" (`Phone::prepare`). Every action has a description in each of its module's language files
(`modules/<id>/lang/<code>.toml`) and an example sentence in its module's `specs.toml` that
`crates/iris-ffi/tests/agent_tools.rs` plays through the boundary to its executor; each family has tests against the
real engine in `crates/iris-cli/tests/actions.rs`. Arguments marked `?` are optional.

| Action | Arguments | exec | Needs | Risk |
|---|---|---|---|---|
| `timer.set` | seconds, label? | timer | schedule | act |
| `timer.sequence` | steps: [{name?, seconds, wait?}], rounds?, label? | timer | schedule, timer_sequence | act |
| `timer.skip` | label?, id? | timer | schedule, timer_sequence | act |
| `timer.cancel` | label?, id?, all? | timer | schedule | act |
| `timer.pause` | label?, id? | timer | schedule | act |
| `timer.resume` | label?, id? | timer | schedule | act |
| `timer.extend` | seconds, label?, id? | timer | schedule | act |
| `timer.show` | label? | timer | – | read |
| `alarm.set` | time, date?, repeat?, days? | alarm | alarm | act |
| `alarm.next` | – | alarm | alarm | read |
| `alarm.show` | – | alarm | alarm | read |
| `alarm.dismiss` | time? | alarm | alarm | delete |
| `reminder.create` | title, date, time, repeat?, days? | reminder | schedule | act |
| `reminder.show` | – | reminder | – | read |
| `reminder.delete` | title, id? | reminder | schedule | delete |
| `reminder.move` | title, id?, date, time | reminder | schedule | act |
| `list.lists` | skip? | lists | workspace | read |
| `list.show` | list or id, done?, skip? | lists | workspace | read |
| `list.search` | query?, tag? (one of them) | lists | workspace | read |
| `list.create` | list | lists | workspace | act |
| `list.update` | list, name?, color?, sort_by?, descending? (one of them) | lists | workspace | act |
| `list.delete` | list | lists | workspace | delete |
| `list.add_section` | list, section | lists | workspace | act |
| `list.rename_section` | list, section, name | lists | workspace | act |
| `list.move_section` | list, section, after? | lists | workspace | act |
| `list.delete_section` | list, section | lists | workspace | delete |
| `list.add` | list, section? or parent, items: `[{title, quantity?, unit?, remark?, due_date?, due_time?, priority?}]`, at most 20 | lists | workspace | act |
| `list.update_item` | id, title?, quantity?, unit?, remark?, due_date?, due_time?, priority?, description?, clear?, add_tags?, remove_tags? (one of them) | lists | workspace | act |
| `list.move_item` | ids, list?, section?, no_section?, parent?, after?, first? | lists | workspace | act |
| `list.check` | ids, or list and section?; done? | lists | workspace | act |
| `list.delete_items` | ids, or list and section?; only_done? | lists | workspace | delete |
| `note.tree` | folder?, depth?, skip? | notes | workspace | read |
| `note.search` | query?, tag? (one of them) | notes | workspace | read |
| `note.read` | id, first? | notes | workspace | read |
| `note.create` | title, text?, folder? | notes | workspace | act |
| `note.append` | id, text | notes | workspace | act |
| `note.edit` | id, old, new | notes | workspace | act |
| `note.rename` | id, title | notes | workspace | act |
| `note.move` | id, folder? | notes | workspace | act |
| `note.reorder` | id, after? | notes | workspace | act |
| `note.pin` | id, pinned | notes | workspace | act |
| `note.tag` | id, add?, remove? (one of them) | notes | workspace | act |
| `note.rewrite` | id, text, first?, last? | notes | workspace, preview | act |
| `note.merge` | ids, into | notes | workspace, preview | act |
| `note.delete` | id | notes | workspace | delete |
| `note.create_folder` | folder | notes | workspace | act |
| `note.rename_folder` | folder, name | notes | workspace | act |
| `note.move_folder` | folder, into? | notes | workspace | act |
| `note.sort_folder` | folder, by, descending? | notes | workspace | act |
| `note.delete_folder` | folder | notes | workspace | delete |
| `tag.list` | unused?, skip? | tags | workspace | read |
| `tag.rename` | tag, name?, color? (one of them), merge? | tags | workspace | act |
| `tag.delete` | tags | tags | workspace | delete |
| `device.volume` | change, percent?, ring? | device | device | act |
| `device.brightness` | change, percent? | device | device | act |
| `device.sound_mode` | mode | device | device | act |
| `device.dnd` | on | device | device | act |
| `task.create` | title, date? | reminder | tasks | act |
| `calendar.event` | title, date, time, minutes? | reminder | calendar | act (asks) |
| `flashlight.set` | on | host (`Phone::call`) | flashlight | act |
| `reminder.snooze` | seconds? | reminder | schedule | act |
| `clock.time` | – | clock | – | read |
| `clock.date` | – | clock | – | read |
| `stopwatch.start` | – | stopwatch | – | act |
| `stopwatch.stop` | – | stopwatch | – | act |
| `stopwatch.reset` | – | stopwatch | – | act |
| `stopwatch.show` | – | stopwatch | – | read |
| `convert.units` | value, from, to | convert | – | read |
| `search.web` | query | device | device | act |
| `music.playing` | – | device | media | read |
| `notification.read` | from? | device | notifications | read |
| `notification.reply` | message, from?, id? | device | notifications | send |
| `music.control` | action, query? | host (`Phone::call`) | media | act |
| `app.open` | app | host (`Phone::call`) | apps | act |
| `navigation.start` | place | host (`Phone::call`) | maps | act |
| `call.start` | contact | host (`Phone::call`) | contacts | send |
| `weather.show` | date?, place? | host (`Phone::call`) | weather | read |
| `calendar.show` | date?, days? | host (`Phone::call`) | calendar_read | read |
| `day.overview` | tomorrow? | host (`Phone::call`) | day | read |
| `battery.show` | – | host (`Phone::call`) | – | read |
| `calculator.compute` | expression | host (`Phone::call`) | – | read |
| `joke.tell` | – | host (`Phone::call`) | – | read |
| `school.next_lesson` | subject? | host (`Phone::call`) | school | read |
| `school.timetable` | date?, days? | host (`Phone::call`) | school | read |
| `school.homework` | days?, subject? | host (`Phone::call`) | school | read |
| `school.exams` | days?, subject? | host (`Phone::call`) | school | read |
| `school.cancelled` | date?, days? | host (`Phone::call`) | school | read |
| `school.messages` | – | host (`Phone::call`) | school | read |
| `research.ask` | question | host (`Phone::call`) | research | read |
| `weather.forecast` | place?, days? | host (`Phone::call`) | weather | read |
| `weather.hourly` | hours? | host (`Phone::call`) | weather | read |
| `calendar.next` | – | host (`Phone::call`) | calendar_read | read |
| `task.show` | date?, days? | host (`Phone::call`) | tasks | read |
| `anime.airing` | date?, days?, all? | host (`Phone::call`) | tracker | read |
| `anime.next` | – | host (`Phone::call`) | tracker | read |
| `anime.behind` | – | host (`Phone::call`) | tracker | read |
| `anime.changes` | – | host (`Phone::call`) | tracker | read |
| `anime.info` | title | host (`Phone::call`) | tracker | read |
| `anime.progress` | title, episode | host (`Phone::call`) | tracker | act (asks) |
| `anime.status` | title, status | host (`Phone::call`) | tracker | act (asks) |
| `anime.refresh` | – | host (`Phone::call`) | tracker | act (asks) |
| `lyrics.show` | song | host (`Phone::call`) | lookups | read |
| `song.recognize` | – | host (`Phone::call`) | apps | act |
| `settings.open` | panel | host (`Phone::call`) | device | act |
| `settings.state` | panel | host (`Phone::call`) | device | read |
| `favorite.list` | – | host (`Phone::call`) | favorites | read |
| `favorite.run` | name | host (`Phone::call`) | favorites | act |
| `memory.remember` | fact | host (`Phone::call`) | memory | act (asks after a result) |
| `memory.recall` | about? | host (`Phone::call`) | memory | read |
| `memory.forget` | fact | host (`Phone::call`) | memory | delete |
| `reminder.rename` | title, id?, new_title | reminder | – | act |
| `reminder.clear` | – | reminder | schedule | delete |
| `entry.undo` | – | engine | – | act |
| `entry.draft` | folder? | draft | workspace, preview | read |

#### Before the question (`Phone::prepare`)

Before each call of one of its own actions the phone is asked what it is about, and changes nothing:
`prepare(action, args)` answers one JSON object.

| Answer | What happens |
|---|---|
| `{"ask": false}` | It is carried out, unless the action itself needs a yes. |
| `{"ask": true}` | The user is asked, also about an action that needs no yes (a favorite marked "ask first"). |
| `args: {"contact": "Oma Erika"}` | The real names, for arguments of the action. The question shows them and `call` gets them. |
| `facts: {"number": "…"}` | What else the question should say. `call` does not get it. |
| `consent: "genius.com"` | This yes also lets the named service be used. Always asks; the question must name it. |
| `{"ok": false, "error": "not_found"}` or `"ambiguous"` with `choices` | Nobody is asked and nothing is carried out; the model reads this. |

`args` and `facts` count whenever the user is asked, whoever asks; so `call.start` answers
`{"ask": false, "args": {"contact": "Oma Erika"}}`, and "Ruf Oma an" is asked about once. Any other answer is `failed`.

**A yes to a service** goes back in the same call: `call(action, args, consent)` has the service after a yes to a question
that named it, spoken or ticked, and nothing otherwise. The app stores the consent there, when it is the service of that
action, and then acts; no other place stores one for the agent. Without it an action whose service has no consent
answers `denied` before anything is sent. A spoken yes to a service counts only when the question was `asked`.

#### What the phone returns (`Phone::call`)

The app answers each of its own actions with one JSON object. `{"ok": true, ...}` carries what the model needs to answer
(the app shows its own card at the same time); `{"ok": false, "error": "<code>"}` says why not. Common codes: `denied`
(a permission is missing), `unavailable` (not set up), `not_found`, `ambiguous` (with `choices`: the model asks which),
`failed`. For an action that does something, `failed` means that the app cannot tell whether it was done, because it took
too long or broke off: "undo" then says that it cannot take it back. When surely nothing was done, the app says why with
another code. A failure may add `message`, a short sentence for the user (for example why the school server refused). Times
are local, `HH:MM`; dates `YYYY-MM-DD`. Nothing more than listed here leaves the phone.

The app sends dates only, never a weekday or "tomorrow": the core adds the day beside every date before the model reads
the result ("The day beside a date" below).

Lookups (risk `read`) can come **from several threads at the same time**, also from others than the one that runs the
turn, so the app's side of them must be thread-safe. An action that changes something never overlaps with another call.
When a lookup throws an exception, the model gets `failed` for it and the other lookups go on.

| Action | `ok: true` carries |
|---|---|
| `school.next_lesson` | `lesson`: `{date}` and the fields of a lesson, or null. When it is cancelled, or stands in place of a lesson of the `subject` asked for, `then`: the next one that takes place, as `lesson`, or null when there is none within two weeks |
| `school.timetable` | `days`: `[{date, lessons}]`, **every** day asked for: an empty list is a day without lessons. A day also has `exams`: `[{subject, kind, room}]` when the school names an exam that day but not its time; it is in no other field |
| `school.cancelled` | `changes`: `[{date}]` and the fields of a lesson, for five days unless `days` says otherwise. A lesson under another one is in its `replaces`, not on its own |
| | A lesson: `{start, end, subject, room, teacher, state}`; `state`: regular, cancelled, changed, irregular, exam. Only when there is something to say: `short`, the subject's short name when the school has a long one too (its homework may carry either), `info`, what the school writes about it, and `replaces`: `[{subject, short, state}]`, the lessons it stands in place of; none of them takes place, whatever its own state says |
| | `missing`: `{exams}` with a code in these three: the exams could not be read, so an exam may be unmarked. It is `denied` when the school does not share them with this account |
| `school.homework` | `homework`: `[{due, subject, text, done}]`; `due` is null when the school names no day |
| `school.exams` | `exams`: `[{date, start, end, subject, kind, room}]`; the times are null when the school does not say them |
| `school.messages` | `messages`: `[{subject, text, unread}]`, with `from` and `sent` (a date) when the school names them |
| `weather.show` | `place, date, condition, temperature, low, high, rain_chance` |
| `weather.forecast` | `place, unit, days: [{date, condition, low, high, rain_chance}]` |
| `weather.hourly` | `place, unit, hours: [{time, temperature, condition, rain_chance}]`; `time` with its date (`YYYY-MM-DDTHH:MM`), since the hours can go past midnight |
| `calendar.show` | `events`: `[{date, start, end, all_day, title}]`; `end_date` only when the event ends on another day than `date` (for an all-day event its last day), so without it the event ends on the day it begins. `start` and `end` are null for an all-day event. `more`: true when there are more than were read. No visible calendar is `unavailable` with a `message`, never an empty list |
| `calendar.next` | `event`: as above, or null |
| `task.show` | `tasks`: `[{title, due, done}]` |
| `day.overview` | `date`, and the parts of that day the phone has: `weather` as in `weather.show`, `lessons` and `exams` as those of one day in `school.timetable`, `events` as in `calendar.show`, with `more_events: true` when there are more than were read, `tasks` as in `task.show` (those due that day), `alarm`: `{date, time}`, the phone's next alarm, or null when there is none. Android names only the next one, so it may ring on another day than the one asked for. When a timer or reminder of Iris hides it, `alarm` is left out and `hidden_by_timer: true` stands in its place, as in `alarm.next`: whether an alarm is set is not known then |
| | `missing`: `{<part>: <code>}`, the parts that could not be read and why (`{"lessons": "failed", "events": "denied"}`), `exams` when only those could not be read. An empty list means that there is nothing that day. A part that is not set up is left out and not named; without any part the answer is `unavailable`. The app has `day` as long as one of the parts except the alarm is set up, so the overview does not wait for the weather |
| `battery.show` | `percent, charging`, while charging `time_until_full`, otherwise `time_until_empty_estimate` (a rough guess); both are ISO 8601 durations such as `PT3H30M` and missing when Android gives no basis for one |
| `calculator.compute` | `expression, result` |
| `joke.tell` | `text` |
| `anime.airing`, `anime.next` | `episodes`: `[{title, episode, at}]` |
| `anime.behind` | `shows`: `[{title, watched, aired}]` |
| `anime.changes` | `changes`: `[{title, episode, was, now}]` (the old and the new airing time) |
| `anime.info` | `show`: `{title, progress, total, status, next_episode, next_at}` |
| `anime.progress` | `title`: the show that was changed, `progress`: the episode it stands at now |
| `anime.status` | `title`: the show that was changed, `status`: its new status, as in the argument |
| `anime.refresh` | nothing more |
| | errors of these three: `rate_limit`, `disabled`, `no_permission`, `unsupported`, `no_app`; of the first two also `not_in_list`, `beyond_total` |
| `lyrics.show` | `found, title, artist`; the lyrics are shown, not returned |
| `song.recognize`, `settings.open`, `navigation.start`, `flashlight.set` | nothing more |
| `music.control` | `confirmed: false`: the command went to the player, which does not say whether it played |
| `app.open` | `app`: the app that was opened |
| `call.start` | `contact`: who is called; `dialer_opened: true` when the dialer opened instead of a direct call |
| `favorite.run` | `name`: the favorite that ran |
| | `app.open`, `call.start`, `favorite.run`, `memory.forget`, `anime.progress`, `anime.status` may answer `ambiguous` with `choices`; the model asks and calls again with the exact choice |
| `settings.state` | `on` |
| `favorite.list` | `favorites`: `[{name, kind}]` (`app` or `link`) |
| `memory.remember` | nothing more, once the fact is stored word for word beside the others; errors: `too_long` (over 140 characters, with `max`), `full` (40 entries: none is pushed out, the user says what goes) |
| `memory.forget` | `fact`: the entry that is gone |
| `memory.recall` | `facts`: `[text]`, only those about `about` when it is given |
| `research.ask` | `answer`: the cleaned research answer; `denied` when the user has not agreed to the research service |

**Only what was confirmed.** `Phone::prepare` gives the real name before the question; this holds at the call all the
same, because things change until the yes. `call.start`, `memory.forget`, `anime.progress`, `anime.status` and a favorite marked "ask
first" act only when exactly one thing has exactly the name in the arguments, whatever its case, white space and Unicode
form. When nothing has the name as it was said, quotes around it and `.`, `!` or `?` after it are passed over too, because
models add them. Not for a show: two seasons can differ in the last sign only ("Rei!", "Rei!!").
What is merely similar is never acted on: the answer is `ambiguous` with `choices`, also for a single one, and the
next call, with the choice word for word, asks the user with the real name. So every choice must lead to one thing when it
comes back: two numbers of one contact are told apart by their label or last digits. These arguments are of the kind
`line`, because names and facts carry punctuation ("Dr. Beispiel", "Termin am 3. Mai").

#### The day beside a date (`iris_agent`, `days.rs`)

The model does not work out weekdays. Every result, from the phone or from a skill, passes one place on its way to the
model. A field whose whole value is a date (`YYYY-MM-DD`) or a local time (`YYYY-MM-DDTHH:MM`) gets a field beside it:
`day` for `date`, `<name>_day` for any other (`at_day`, `due_day`). Its value is the code of the weekday, with
`yesterday`, `today` or `tomorrow` when it is that near: `"date": "2026-11-20", "day": "fri"`,
`"at": "2026-11-19T16:00", "at_day": "thu tomorrow"`. "Today" is the turn's clock in the zone of the request. The date
itself stays, so the model can copy it into an argument. The tables here list what is sent, without these fields.

- In a list, entries with the same date in the same field get the day once, at the first of them.
- `ends_at` of a timer gets it only when the timer does not end today.
- Fields for words get none, even if they look like a date: `title`, `text`, `name`, `label`, `subject` and the others in
  `WORDS`. A new field for free words goes there too. `was` counts as a time only with a time of day, since it can also
  be an old title.
- An object with `weekday` (`clock.date`) has its day already.
- Only the text for the model changes. The app (`done`) and the evals' checks see the result as it was returned.

#### What the core's skills return (`Reply::tool_result`)

The model gets facts and writes the answer itself; the skill's sentence and card go to the app only. The shape is that
of the phone's actions: `{"ok": true, ...}` or `{"ok": false, "error": "<code>", ...}`, no field that says nothing.
Times are local, `YYYY-MM-DDTHH:MM`, or `HH:MM` where no day belongs to them; weekdays are the codes of the arguments
(`mon`). A skill does not give the weekday of a date, the core adds it (above). `confirmed: false`: handed to another
app that does not say whether it did it. A skill that gives no data still sends its sentence as `text`.

`permission` names a permission that is missing for certain; it stands beside `denied` or `will_ring: false`.
`may_need_permission` names one that may be the cause: the phone cannot tell a missing permission from another reason.
`own_notifications` means that Iris may show her own notifications, for timers and reminders; `notifications` is the
access to those of other apps, for `notification.*` and `music.playing`.

**Which one is meant** (`iris-skills`, `choice.rs`). Every entry of `choices`, and of the lists a `not_found` comes
with, carries an `id`: four letters and digits, more only where two of all there are would begin the same way. The same
call with that `id` reaches exactly this entry, so two reminders of the same name, a timer without one, or Sam beside
Samira can all be chosen. The `id` decides alone: the name beside it is not needed and not looked at (`unless` in
`modules/README.md`), and when nothing has it any more the result is `not_found` with what there is now, never the entry
the name would fit. It is worked out from the entry's own key for every call and nothing is remembered. The model does
not see the results of earlier turns, so when the user answers in the next turn, it makes the call again, gets the
choices with their `id` and picks one (`evals/erinnerung_welche.toml`). Without an `id`, a reminder or a sender of
exactly the name goes before one that only contains it; the name of an app means all its conversations. `text` stands
with a notification only when another choice has the same sender and app: its first 60 characters. The key of a
notification stays on the phone.

**Notes and tags** (`iris-skills`, `notes/`, `tags.rs`). A note is named by its short `id`, a folder by its path
(`Schule/Mathe`), a tag by its name. Every call is one change in the workspace, carried out whole or not at all, and a
part of the request's step, so `entry.undo` takes it back with the rest.

| Tool | `ok: true` carries |
|---|---|
| `note.tree` | `folder?` (the one asked for), `total`: notes at any depth, `notes?`: `[{id, title, pinned?, tags?}]` directly in it, `folders?`: `[{path, total, notes?, more?}]`, the upper levels first, `more?`; at most 200 folders and notes, three levels unless `depth` says otherwise. No texts |
| `note.search` | `notes`: `[{id, title, folder?, pinned?, tags?, found?}]`, at most 20, `found` a piece of the text around the words, `more?`, `left_out?`: words of one or two letters that no note has beside the longer ones, so these were found without them |
| `note.read` | the note as above, `modified`, `lines` in all, `first?`, `text` exactly as stored, `more?`: lines that follow; at most 400 lines at a time |
| `note.create`, `note.append`, `note.edit`, `note.rename`, `note.move`, `note.reorder`, `note.pin`, `note.tag`, `note.delete` | the note as it is then, without its text. `was`: the old title or folder. `new_tags`: tags nobody had before. `sorted_by`: the folder shows its notes in another order than the one just made |
| `note.rewrite`, `note.merge` | the note that is there afterwards, as above, without its text |
| `entry.draft` | `only?`: the draft holds this folder and what is below it, not the rest |
| `note.create_folder` | `folder`, `also_created?`: folders above it that were missing |
| `note.rename_folder`, `note.move_folder`, `note.sort_folder` | `folder`, `was?`, `by` and `descending` of a sorting |
| `note.delete_folder` | `folder`, `notes`, `folders?`; `stays: true` for the inbox, which is emptied and never deleted |
| `tag.list` | `tags`: `[{tag, color?, notes?, items?}]`, at most 50, `more?` |
| `tag.rename` | `tag`, `color?`, `was?`, `merged?`, `notes?`, `items?` |
| `tag.delete` | `tags`, as in `tag.list` |

`found` and `text` hold what the person wrote. A refusal has the argument in `at` and the facts the model can go on with:
`not_found` with `value`, `ambiguous` with `count` (the passage `old` stands there more than once), `name_taken` and `cycle`
with `name`, `long_line` with `line`, `invalid` with `reason?`, `changed_since`, `busy`. No tool makes a folder on the way:
`note.create` into one that is missing is `not_found`, so a misheard name does not become a folder; `note.create_folder` makes
a path. A note without a folder goes to the inbox ("Eingang"), which the core makes in a step of its own, so undoing the first
note leaves it there. There is no tool that deletes all notes at once. What the user says offline still can, after a question.

**Lists** (`iris-skills`, `lists/`). A list and a section are named by their names, an item by its short `id`. "Einkauf"
and "Einkaufsliste" are the same list; a part of a name is enough when only one fits. Otherwise `not_found` carries the
`lists` (or `sections`) there are and `ambiguous` the `choices`. As with the notes, every call is one change and a part of the
request's step.

An item reads the same everywhere: `{id, title, done?, quantity?, unit?, remark?, due?, priority?, tags?}`, in a call that is
about more than one place also `list`, `section?` and `parent?` (the `id` of the item it is below). `due` is a day, or a day
and a time on the user's clock.

| Tool | `ok: true` carries |
|---|---|
| `list.lists` | `lists`: `[{list, open, done?, overdue?, color?, sorted_by?, descending?, sections?}]`, at most 100, `more?`; `sections` are names |
| `list.show` with `list` | the list as above, `items?`: those above all sections, `sections?`: `[{section, items?}]`, also the empty ones, `more?`; the open items unless `done` is true, at most 100. An item stands before those below it, with `overdue?`, the first 80 characters of its `description?` and `description_cut?` |
| `list.show` with `id` | the item with its whole `description?`, `overdue?`, `items?`: everything below it, done or not |
| `list.search` | `items`, done or not, at most 20, `found?`: a piece of the text around the words, `more?`, `left_out?` as with the notes |
| `list.create`, `list.update` | the list as above, `was?`: the old name |
| `list.add_section`, `list.rename_section`, `list.move_section` | `list`, `sections`: all names in their order, `was?` |
| `list.add` | `list`, `section?`, `parent?`, `items`: `[{id, title}]`, `already?`: the items that are open there under the same title and were not added again, `list_created?`, `section_created?`. All entries are added or none |
| `list.update_item` | the item, `was?`: the old title, `new_tags?` |
| `list.move_item` | `items` as they are then; `list`, `section` and `parent` once beside them when all share them; `sorted_by?` as with the notes |
| `list.check` | `done`, `items`: `[{id, title}]` that were changed, at most 50, `more?`, `list?`, `section?`. What is below a finished item is finished with it, and an opened one opens those above it |
| `list.delete` | `list`, `deleted`: how many items, `sections?` |
| `list.delete_section` | `list`, `section`, `items_stay` |
| `list.delete_items` | `deleted` with everything below them, `items`: the first ten titles, `changed_meanwhile?`, `list?`, `section?` |

Refusals are those of the notes. `list.create` does not make a second list whose name differs only in the word for a list
(`name_taken` with the `name` that is there). `list.add` makes a missing list or section, and says so. A `due_time` needs a
day: without one it is `missing_field` at `items[1].due_date`. Offline the user can name lists and items in a sentence but no
sections, amounts or days.

**Whether it will ring.** The phone can refuse an alert, or take one that nobody would hear (`Phone::schedule` answers
false). The core then asks `has_capability("ring_timer")` or `has_capability("ring_reminder")`, by the kind of the entry,
since the user can switch them off separately: false means the permission is missing, true that something else went
wrong. No result claims an alert that will not come:

| What happened | What is kept | Result |
|---|---|---|
| a new timer will not ring | nothing, also no step for undo | `ok: false`, `denied` with `permission: "own_notifications"`, or `failed` |
| a timer that runs or is paused was changed, a reminder made, moved, renamed or snoozed, and it will not ring | the entry with its change; the app plans a reminder again once it may | `ok: true` with the data and `will_ring: false`, and `permission: "own_notifications"` when it is missing |
| undo brought back an entry that will not ring | the entry | the same fields on that entry in `undone`; it is named before the others |
| planned, but `has_capability("ring_exact")` is false | as usual | `may_ring_late: true`, on the entry in `undone` after an undo |

A reminder that went to the task app or the calendar has none of these fields: that app reminds of it.

**Timer sequences** (`iris_core::sequence`). Steps that run one after the other are one entry of the kind `TIMER` with the
field `sequence`: `{"steps": [{"name", "duration_ms", "wait"}], "rounds", "at"}`, `at` counted from 0 over all rounds. The
`due_at`, `duration_ms` and `remaining_ms` of the entry are those of the step that runs. After a step with `wait` the
sequence waits for the user: `due_at` is null and `remaining_ms` 0. An entry whose `sequence` cannot be read is a plain
timer.

- **The app moves a sequence on when it rings**, without the core. `specs/timer_sequence.json` holds the cases both sides
  must fulfil: a step begins when the one before was to end, however late the alarm comes; a step that waits is never
  passed; after a pause, a skip or a wait the clock counts from now. An app that does this answers
  `has_capability("timer_sequence")` with true. Otherwise `timer.sequence` and `timer.skip` are not offered, because an app
  that drops the field would ring for the first step only.
- **For the model** a sequence has `step`: `{number, of, name?, left_seconds?, ends_at?}`, `round`: `{number, of}` with more
  than one round, and `waiting: true` while it waits. `left_seconds` and `ends_at` beside `step` are of the whole and are
  missing as long as a step still waits for the user. `timer.extend` is for the step that runs; the other actions are for
  the sequence. The name of a step finds its sequence when no timer has that name.
- **Undo.** Its start can always be taken back. A pause, a skip or an extension only while the sequence stands at the step
  where the change left it, otherwise nothing happens and the error is `moved_on`. After a pause, a skip or a cancellation
  is taken back, the step goes on with what was left of it then; without an extension it ends when it was to end, and if
  that has passed, the error is `moved_on` too.
- **Without a model** a running sequence can be handled, but not set up. A sentence with several lengths of time sets no
  timer at all.

**Why no alarm was turned off.** `not_found` of `alarm.dismiss` has the `time` when the user named one, and says what
Iris knows. The first four also come at once, without a question, the others only after the yes:

| Field | What it means |
|---|---|
| `reported: false` | the phone names no alarm. That is not the same as none being set: whether every clock app tells the phone is not known |
| `other_app: true` | the alarm at `next` belongs to another app and Iris cannot turn it off. One of the clock app she can, by its time |
| `app_unknown: true` | the same, but the phone does not tell whose the alarm at `next` is |
| `hidden_by_timer: true` | with `reported: false`: a timer or reminder of Iris rings before any alarm, and until then the phone does not show whether an alarm is set after it. Also in the results of `alarm.next` and `alarm.show`, which are `ok` |
| `at` | when the alarm of the question rings or rang |
| `may_be_ringing: true` | its time has come, or something rings that did not at the question |
| `ringing_stopped: true` | what rang at the question no longer does |

| Action | `ok: true` carries | Errors besides `unavailable`, `denied`, `failed` |
|---|---|---|
| `timer.set` | `label?, seconds, ends_at, may_ring_late?` | `denied` names the `permission` |
| `timer.show` | `timers`: `[{label?, left_seconds, ends_at}]`, a paused one with `paused: true` in place of `ends_at` | `not_found` with the `timers` there are |
| `timer.sequence` | `label?, steps`: `[{name?, seconds, wait?}]`, `rounds?`, `seconds` of all rounds, `ends_at?`, `may_ring_late?` | as `timer.set`; `too_few_steps` with `min_steps`, `too_many_steps` with `steps, max_steps`, `too_long` with `seconds, max_seconds` |
| `timer.skip` | the sequence as below, or `label?, finished: true` after the last step | as `timer.pause`, with sequences only |
| `timer.pause`, `timer.resume`, `timer.extend` | one timer as above; `added_seconds`; `changed: false` when it already was paused or running; `will_ring: false` or `may_ring_late` | `not_found` with `timers`, `ambiguous` with `choices` (timers) |
| `timer.cancel` | `cancelled`: timers as above; several only with `all` (with `label`: all of that name) | the same |
| `alarm.set` | `at`, or `time, repeat, days?`; `confirmed` | `no_start_day` with `would_ring`: a repetition that should begin later than the clock app would ring it first; `only_next_time` with `at, would_ring`: a single alarm for another day than the clock app would ring it on. Android hands it no date |
| `alarm.next` | `next?`: a time; without it the phone reports no alarm, or with `hidden_by_timer: true` cannot show it | |
| `alarm.show` | `opened: "clock_app"`, `next?` (Android tells no other alarm) | |
| `alarm.dismiss` | `time?`, `confirmed: false` | `not_found` with `dismissed: false`, `next?` and the fields below |
| `reminder.create` | `title, at, repeat?, days?`; `list` or `calendar` when it went there; `unreachable` with `saved_in: "iris"` when that app did not take it; `will_ring: false` or `may_ring_late` | |
| `reminder.show` | `reminders`: `[{title, at, repeat?, days?}]` | |
| `reminder.move`, `reminder.rename` | the reminder as it is now, `was`: the old time or title; `will_ring: false` or `may_ring_late` | `not_found` with the open `reminders`, at most 10, `more`; `ambiguous` with `choices` (reminders) |
| `reminder.delete` | the deleted reminder | the same |
| `reminder.snooze` | the reminder, `seconds`; `will_ring: false` or `may_ring_late` | `not_found` |
| `reminder.clear` | `deleted`: how many | |
| `task.create` | `title, date?, list` | |
| `calendar.event` | `title, at, minutes, calendar` | |
| `stopwatch.*` | `seconds, running` | |
| `clock.time`, `clock.date` | `time`; `date, weekday` | |
| `convert.units` | `value, from, result, to` | `unknown_unit` with `units`, `incompatible_units` |
| `device.volume`, `device.brightness` | `change`, `percent` as the phone reports it; `volume`: `media` or `ring` | `missing_field`; `denied` names the `permission`, whose screen is open (`opened`) |
| `device.sound_mode`, `device.dnd` | `mode`; `on` | |
| `search.web` | `query`, `opened: "browser"` | |
| `music.playing` | `title, artist?` | `no_title`; `unavailable` with `may_need_permission: "notifications"` |
| `notification.read` | `notifications`: `[{from, text}]`, at most 10; `more`: how many are left out | |
| `notification.reply` | `to`, `confirmed: false` | `not_found`, after an `id` with the `choices` there are; `ambiguous` with `choices`: `[{id, from, app, text?}]`, at most 20, `more` |
| `entry.undo` | `undone`: `[{kind, title, was}]` (`created`, `deleted`, `changed`), with `will_ring: false` or `may_ring_late` where it applies, at most 10, `more`; `phone_settings: true`; `not_undone`: what stays | `nothing_to_undo`, `cannot_undo` with `not_undone`, `setting_not_restored`, `moved_on` or `changed_since` with `kind, title` |

#### Inventory: everything Iris does today, and how the assistant reaches it

| Iris function (classifier label / skill) | Local | Tool | Remark |
|---|---|---|---|
| timer set / query / cancel / pause / resume / extend / next step of a sequence | yes | `timer.*` | setting up a sequence needs the model |
| alarm set / next / list / dismiss | yes | `alarm.*` | dismissing asks first |
| reminder create / list / delete / move / snooze / rename / delete all | yes | `reminder.*` | repeats daily, on weekdays, weekly or on certain weekdays (`days`); snooze acts on the reminder that rang last |
| lists: add / read / check / remove / check all / check common / move / rename / empty | yes | `list.*` | offline one named entry goes at once, several and emptying ask first; the tools always ask before deleting |
| lists: sections, amounts, remarks, days, priority, tags, subtasks, order, search | – | `list.*` | |
| notes: add / read / remove | yes | `note.*` | what is said offline names a note by its words and reads the latest 20; deleting asks first |
| notes: folders, order, tags, search, changing a passage | – | `note.*`, `tag.*` | |
| notes: delete all | yes | `note.delete_folder`, per folder | asks first; offline only what was there at the question |
| undo the last request | yes | `entry.undo` | the engine's own steps, as for "mach das rückgängig" |
| tidy up entries ("Ordne meine Erinnerungen") | – | `reminder.show`, `list.show`, `note.tree` + `reminder.rename`, `list.move_item`, `list.update_item`, `note.create_folder`, `note.move`, `note.rename` | the model proposes in its answer and changes only after a yes (system prompt) |
| time, date | yes | `clock.time`, `clock.date` | |
| stopwatch | yes | `stopwatch.*` | |
| unit conversion | yes | `convert.units` | units as words of the user's language |
| volume, brightness, sound mode, do not disturb | yes | `device.*` | system permissions as for a spoken request |
| system settings panels (Wi-Fi, Bluetooth, mobile data, airplane mode, NFC, location, battery saver, display, sound) | yes | `settings.open`, `settings.state` | Android lets apps open the panel, not switch; state only for Wi-Fi, airplane mode and location |
| web search in the browser | yes | `search.web` | |
| what is playing | yes | `music.playing` | |
| song recognition | yes | `song.recognize` | opens the recognition app (Audile) |
| lyrics | yes | `lyrics.show` | only with the user's consent to online lookups (`lookups`); the title goes to genius.com; the model learns only whether they were found |
| notifications: read / reply | yes | `notification.read`, `notification.reply` | a reply always asks "send?" first; it keeps its sentences (`message`) |
| flashlight on / off | yes | `flashlight.set` | |
| music: play (with a query) / pause / next / previous | yes | `music.control` | |
| open an app | yes | `app.open` | several matches: the app answers `{"ok":false}` with the choices, the model asks |
| favorites (the user's own shortcuts) | yes | `favorite.list`, `favorite.run` | one marked "ask first" waits for a yes |
| navigation | yes | `navigation.start` | |
| call | yes | `call.start` | asks first; several numbers: the app answers with the choices, the model asks |
| weather (day, place), several days (next rain, rainy days, week), next hours | yes | `weather.show`, `weather.forecast`, `weather.hourly` | the hourly chart is the weather app's data for the user's place |
| calendar: read out, next appointment | yes | `calendar.show`, `calendar.next` | read permission |
| calendar: create | yes | `calendar.event` | asks "write it?" first |
| task app: create, read | yes | `task.create`, `task.show` | task app set up and switched on |
| day overview | yes | `day.overview` | |
| battery (level, time left) | yes | `battery.show` | |
| calculator | yes | `calculator.compute` | digits and operators only |
| joke | yes | `joke.tell` | |
| school: next lesson (of a subject), room, teacher, timetable (first/last lesson, breaks, free periods, longest day), homework, exams, cancellations, messages | yes | `school.*` | the app returns lessons with times, rooms and teachers; the model works out the rest |
| anime tracker: airing (mine or all), next episode, behind, changes, a show's state | yes | `anime.airing`, `anime.next`, `anime.behind`, `anime.changes`, `anime.info` | reads the tracker app's shared lists |
| anime tracker: progress, status, refresh | yes | `anime.progress`, `anime.status`, `anime.refresh` | asks first, as the spoken way does; the tracker's own write permission and rate limit stay |
| memory: remember, recall, forget | yes | `memory.remember`, `memory.recall`, `memory.forget` | only with the memory setting on (`memory`); forgetting asks first |
| knowledge question with web research | – | `research.ask` | the research service the user chose (Lumo); the question keeps its sentence (`message`) |
| translation | yes | – | the model translates itself; nothing leaves for a second service (lingva.ml stays the local way) |
| smalltalk | yes | – | answered by the model, or locally |
| repeat, say again, revise, "the second one" | yes | – | the history the app sends; `balanced`: what the core said or did last it repeats itself |

**Stated on purpose.** A calendar entry with a repeat and an alarm further than a year ahead are not offered. Every tool
is offered at once (about 30,700 characters of tool definitions with all capabilities, compact JSON; roughly 9,000 tokens
by the usual 3 to 4 characters per token, not measured with a tokenizer); offering only the tools a request needs would
cost less and is not built.

Adding an action means adding it to its module (`modules/<id>/module.toml` with its risk, a description per language in
`lang/`, an example sentence in `specs.toml`), the `act` of its executor (or the app's capability for `Phone::call`), and
tests for rejected and unavailable operations. A new feature is a new module directory; nothing else lists it. The steps
across core and app are in `.claude/skills/add-capability/SKILL.md`.

## Tidying up entries (`iris-cloud::organize`)

After the core created a reminder, task, note or list item, the AI may propose a clean title ("ich muss noch um
16:30 mit dem Hund raus" becomes "Mit dem Hund rausgehen") and, for list items, a list. It gets the sentence, the
new entries and all list names as JSON, plus the user's own rules. "Ordne meine Erinnerungen / Aufgaben / Listen"
sends all open entries of that kind. The answer must be one JSON object; the core keeps only:

- entries of this request, and only title and list (dates, times, repetitions, deletions are not in the template);
- titles without clock times or dates, at most 80 characters;
- existing lists, or new ones only when allowed; a list the user named in the sentence stays.

By default Iris reads the proposal and changes nothing before a yes; without confirmation it applies it and says
what it saved ("undo" still works). If the AI fails, the entry stays as it was said.

## Undo: one request is one step

`entry.undo` and "mach das rückgängig" take back everything the last request changed, or nothing of it: all halves of a
sentence, all tool calls of a turn, entries and settings of the phone alike. Said again, the request before that one goes
back. Entries and settings can be taken back for ten minutes after the last change of the request
(`Engine::undo_ttl_ms`), what it wrote in the workspace for as long as the conversation goes on.

- **Never the request that asks.** A turn that has written something and then calls `entry.undo` takes back the request
  before it, and what it does itself stays its own step. Without another step the error is `nothing_to_undo`. When it has
  changed the same entry as the request it wants to take back, nothing happens and the error is `changed_since`.
- **Across a confirmation.** What is done after the yes, ticked or said in a later turn, belongs to the request that
  asked, and so does what the model still does after a no. If a later request has changed or taken back something by then,
  or the user has taken the step back on the screen, the yes begins a step of its own.
- **All or nothing.** An entry that cannot go back keeps the whole step from going back: a timer sequence that went on
  (`moved_on`), or an entry that is no longer as the step left it, because the user changed or deleted it in the app or
  because it rang (`changed_since`). Nothing of the user's own is ever deleted along. What the user changed between two
  changes of the same request stays: a name or a list by itself, everything about the time together. An entry that the
  request made itself then does not go back (`changed_since`). The workspace refuses in the same
  way: `changed_since` with `rows` (`{"kind","title","reason"}`), `draft_open`, `busy` or `failed`.
- **Always the last request.** What has no way back is a part of the step too: an alarm in the clock app, a message, an
  event, a task, the stopwatch, and everything the app carries out by itself (`exec = "host"`) with `ok: true` or with
  `failed`, unless its risk is `read`. Entries and settings have none after their ten minutes. A step of nothing else changes nothing: the
  error is `cannot_undo`, and `not_undone` names what stays. When the request did other things as well, those go back and
  `not_undone` stands beside `undone`. It names ten entries and ten actions at most, one of each sort first; a last
  `{"more": n}` counts the others.
- **An older request is never taken in its place.** A step that cannot go back, or of which nothing is left
  (`nothing_to_undo`, such as a timer that has rung), stays the one that is meant for the rest of the conversation.
- **What the app does without the core**, such as an answer of its own local mode, it reports with
  `IrisCore.acted_elsewhere(action, args)`. That is a request of its own like any other.
- **The conversation is the limit.** Nothing from before it began is taken back: `began_at` of `agent_turn`, or
  `IrisCore.conversation_began` before a `process`, else the moment `set_workspace` was called. After a restart the workspace still knows the steps of the conversation, also those
  that wrote nothing there: each gets a step in the workspace that says what it did elsewhere. It says so from each change
  on, not only at the end, because the app may end in the middle of a request.

A skill that does something for which the host gives no way back says so with `Cx::lasting`.

The result, as the model reads it:

- `undone`: `{"kind","title","was"}`, at most ten; `more` counts the rest. `kind` is `reminder`, `timer`, `note`, `folder`,
  `list`, `section`, `list_item`, `tag` or `place`; `was` is `created`, `deleted` or `changed`.
- `lost`: what is not as it was, because the person has deleted a tag since. `{"kind","title","tag"}` came back without
  `tag`; `{"kind":"tag","title"}` is a tag that was renamed or recoloured in the step and stays deleted. When there is
  nothing else to take back, the undo is refused (`changed_since`) and the step can go back once the tag is there again.
- `changed: false`: nothing was left to do, because all the step did was to add a tag that is deleted since. The step
  counts as taken back.
- `not_undone`: what stays as it is. `{"did", …}` is an action without a way back, with what tells it from others. The
  others are entries as in `undone` and settings (`{"kind":"phone_settings"}`), when they were changed more than ten
  minutes ago or before a restart.

## The workspace across the boundary (`iris-ffi`, `Workspace`)

The core's own notes and lists (docs/adr/0009) live in `workspace.db`, which only the core opens. The app holds a
`Workspace` for its screens and hands it to the assistant with `IrisCore.set_workspace`. The JSON of `query`, `apply`, `undo`
and `import_legacy` is documented on these functions in `crates/iris-ffi/src/workspace.rs`.

- **No workspace, no tools.** `Capability::Workspace` is answered by the engine and not by the phone: an action that needs
  it is on offer once the workspace is set. There is no second place notes could go to instead.
- **Steps.** A request of the agent gets a step in the workspace with its first change there (`Cx::workspace_step`). It ends
  with the turn, or stays open while the turn waits for a yes. A request that changes nothing there but something
  elsewhere gets its step at the end of the turn. The engine knows the store only through
  `iris_core::steps::StepStore`. What the last run of the app left open is ended by `set_workspace`, once per process, so a
  second `Workspace` on the same file (a broadcast receiver) ends no step of a running turn.
- **Who changed it.** `apply` makes steps of the person, `import_legacy` one of its own that is never taken back. No caller
  can say otherwise. `entry.undo` only takes back steps of the agent.
- **News.** `WorkspaceListener.changed(tables)` comes after a change is kept, on the thread that made it, without a lock on
  the workspace. It must not call `IrisCore`.
- **Busy.** A write takes the lock on the file at once and waits five seconds for another connection. The boundary and the
  steps of the agent try once more; then the answer is `busy`, and nothing was changed.

## Memory (`iris-cloud::memory`)

Modelled on LibreChat's key/value memory and Letta's bounded blocks: at most 40 named entries ("name: Ada") of
140 characters, visible and deletable on the Memory screen, a switch that stops sending without deleting.
Earlier "- fact" lists are taken over as fact_1, fact_2, ...

- Sent once per conversation session (a session ends after 30 minutes without a question to the AI, on a
  provider change or when the memory settings change). Lumo's own chat gets it in its setup message; stateless
  APIs get it as one pinned context message at the start of the session's history, never inside each request text.
- With "Learn from conversations" (on by default) the AI may add `"memory": "set key: value; forget key"` to a
  reply. At most three changes per reply are applied, after checks; Iris says what it noted.
- "Weißt du noch, wie ich heiße?" is answered from the memory on the phone, without a request.

## Research AI (`iris-cloud::research`)

An optional second AI only for knowledge questions ("Wer war der 17. Präsident der USA?"), typically a stronger
model than the everyday assistant (for example Lumo Max for research, a small Venice model for conversation and tidying up).

- The research model gets `research::prompt`: a short instruction (three or four sentences of plain prose, no
  introduction, lists, links or citations, say so when unsure) and the bare question. No app rules, no memory, no history.
- Its answer goes through `research::clean` (Markdown, lists, links, citation marks and "Hier ist die Antwort:" removed,
  cut at a sentence end) and is shown and read aloud instead of an answer from the assistant AI.
- The assistant AI gets only a note in its local history that the user looked the question up; no extra request is made.
- A follow-up ("und der 18.?") goes to the research AI again with the earlier question attached.
- When the research AI fails, Iris says so; it does not quietly ask the weaker assistant model instead.

## Lumo is a web page, not an API

Lumo is driven through its web chat. Since late 2026 Lumo refuses a chat message that installs another assistant's
protocol or persona ("Ich bin Lumo und bleibe Lumo"), so Iris no longer sends a rules message or a JSON protocol to Lumo:

- Conversation turns are plain requests in the user's voice (`research::chat`); the memory goes along once, in a chat's
  first message, as background the user gave. Lumo cannot propose memory entries or phone actions; the local assistant
  handles those.
- Knowledge questions use the research prompt above; Lumo's web search is switched on for them where offered.
- Tidying up entries asks for one JSON code block; the answer is checked by `organize::apply` as for every provider.
  Lumo thinks before answering (about 18 s measured), so this waits up to 40 s instead of 12 s.
- Proton's modals are `<dialog>` elements without a role; the page script recognises them, and uses the visible
  "New chat" button rather than the copy in the collapsed sidebar.
