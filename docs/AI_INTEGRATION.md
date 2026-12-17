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

An answer to an open question of the core stays local in every mode. **Difficulty** (`router::difficulty`) is judged by
the shape of the request, not its topic: *hard* when it holds several requests, data to look up and combine, a question
about earlier turns (words in `lang/router/<code>.toml`), or something the network does not read as a local action;
*easy* when it is one action of at most 8 words the network is at least 95 % sure of; *normal* in between (at most 14
words, at least 75 %). "Zeig mir, wo ich als Nächstes hin muss" is easy; "Zeig mir meinen Stundenplan für die Woche und ob
ich Hausaufgaben habe" is hard (`specs/router.toml`, tested with the real network).

**Tiers.** The user picks one model per tier (Blitz, Standard, Max, Private). With tier `auto` an easy request goes to
Blitz, a normal one to Standard, a hard one to Max; a missing tier takes the nearest one that is set. With **only private
models** every request goes to the Private tier (a model whose provider keeps no prompts, from the provider's catalog,
never from the name); without one, the request stays local (`no_private_model`). Venice end-to-end encrypted models are
refused: they have no native tool calls.

### What the model gets

The system prompt (`lang/agent/<code>.toml`: weekday, date, time, zone, how to use the tools), the memory the app sends
(at most 8 KiB, only what the user let Iris keep and only with the memory setting on), the last 12 user and assistant
texts the app sends, the sentence, the tools on offer (`Engine::available_actions`: only actions the phone can carry out
now) and **the results of the tools it called**: what a skill answered ("Milch und Eier stehen auf der Einkaufsliste") and
what a reading action of the phone returned (a timetable, notifications). That is the change to contract v2, where the
planner never saw what a step returned: a request like "Stundenplan und Hausaufgaben" cannot be answered otherwise. The
app decides what a reading action returns (`Phone::call`) and keeps masking what it knows to be private.

### The loop (`Agent`)

1. The model answers with tool calls or text. At most 8 calls per answer, 6 rounds per request.
2. Each call is checked (`Registry::check_call`): a known tool that was offered, a JSON object of at most 8 KiB, no unknown
   or missing argument, every value in its type and range, a moment more than a minute ahead of the turn's clock. A call
   that fails the check is not carried out; the model gets `{"ok":false,"error":"<code>"}` and may correct it.
3. A tool whose risk is `send`, `delete` or `pay` (or that is marked `confirm`) waits for the user (`agent_turn` answers
   `confirm`, the app asks, `agent_confirm(yes)`). A no tells the model `declined`; a new request drops the waiting call.
   The skill does not ask a second time (`Cx::confirmed`).
4. A core action runs its skill with the checked values (`Engine::execute`, **never a sentence to read again**); an action
   of the phone goes to `Phone::call(action, args)`. A skill that asks a question inside the loop has its question
   dropped and sent to the model, which asks the user in its answer.
5. The model's text is the answer; the replies of the skills on the way (with their cards) go to the app.

**Permissions and confirmations stay.** Android's runtime permissions are checked by the same device code as for a
spoken request. A calendar entry, a reply to a notification, dismissing an alarm and deleting are confirmed by the user
before they happen.

**Dismissing a question.** `Engine::cancel_question` drops the open question and nothing else: running timers and
existing entries stay, and nothing is created from the half-finished request.

#### The actions (56)

`exec` is the skill that carries it out; `host`: the app carries it out with its checked values (`Phone::call`). Needs:
capabilities the host must report (`Phone.has_capability`). Risk: `read`, `act`, `send`, `delete`, `pay`; the last three
wait for the user. Every action has a test in `crates/iris-cli/tests/actions.rs` (`every_action_of_the_registry_has_a_test_here`
and `..._has_an_executor_that_knows_it` keep the table and the tests honest) and a description in every language file
(`lang/tools/<code>.toml`). Arguments marked `?` are optional.

| Action | Arguments | exec | Needs | Risk |
|---|---|---|---|---|
| `timer.set` | seconds, label? | timer | schedule | act |
| `timer.cancel` | label?, all? | timer | schedule | act |
| `timer.pause` | label? | timer | schedule | act |
| `timer.resume` | label? | timer | schedule | act |
| `timer.extend` | seconds, label? | timer | schedule | act |
| `timer.show` | label? | timer | – | read |
| `alarm.set` | time, date?, repeat? | alarm | alarm | act |
| `alarm.next` | – | alarm | alarm | read |
| `alarm.show` | – | alarm | alarm | read |
| `alarm.dismiss` | time? | alarm | alarm | delete (confirm) |
| `reminder.create` | title, date, time, repeat? | reminder | schedule | act |
| `reminder.show` | – | reminder | – | read |
| `reminder.delete` | title | reminder | schedule | delete (confirm) |
| `reminder.move` | title, date, time | reminder | schedule | act |
| `list.add` | list, items | lists | – | act |
| `list.show` | list? | lists | – | read |
| `list.check` | item, list? | lists | – | act |
| `list.remove` | item, list? | lists | – | delete (confirm) |
| `list.check_all` | list | lists | – | act |
| `list.check_common` | list, other | lists | – | act |
| `note.add` | text | notes | – | act |
| `note.show` | – | notes | – | read |
| `note.remove` | text | notes | – | delete (confirm) |
| `device.volume` | change, percent?, ring? | device | device | act |
| `device.brightness` | change, percent? | device | device | act |
| `device.sound_mode` | mode | device | device | act |
| `device.dnd` | on | device | device | act |
| `task.create` | title, date? | reminder | tasks | act |
| `calendar.event` | title, date, time, minutes? | reminder | calendar | act (confirm) |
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
| `notification.reply` | message, from? | device | notifications | send (confirm) |
| `music.control` | action, query? | host (`Phone::call`) | media | act |
| `app.open` | app | host (`Phone::call`) | apps | act |
| `navigation.start` | place | host (`Phone::call`) | maps | act |
| `call.start` | contact | host (`Phone::call`) | contacts | send (confirm) |
| `weather.show` | date?, place? | host (`Phone::call`) | weather | read |
| `calendar.show` | date?, days? | host (`Phone::call`) | calendar_read | read |
| `day.overview` | tomorrow? | host (`Phone::call`) | weather | read |
| `battery.show` | – | host (`Phone::call`) | – | read |
| `calculator.compute` | expression | host (`Phone::call`) | – | read |
| `joke.tell` | – | host (`Phone::call`) | – | read |
| `school.next_lesson` | – | host (`Phone::call`) | school | read |
| `school.timetable` | date?, days? | host (`Phone::call`) | school | read |
| `school.homework` | days? | host (`Phone::call`) | school | read |
| `research.ask` | question | host (`Phone::call`) | research | read |

#### Inventory: everything Iris does today, and how the assistant reaches it

| Iris function (classifier label / skill) | Local | Tool | Remark |
|---|---|---|---|
| timer set / query / cancel / pause / resume / extend | yes | `timer.*` | |
| alarm set / next / list / dismiss | yes | `alarm.*` | one-off and repeating (daily, weekdays, weekly) |
| reminder create / list / delete / move / snooze | yes | `reminder.*` | repeating via `repeat`; snooze acts on the reminder that rang last |
| lists: add / read / check / remove | yes | `list.*` | "empty a list" (asks first) stays spoken |
| notes: add / read / remove | yes | `note.*` | "delete all notes" (asks first) stays spoken |
| time, date | yes | `clock.time`, `clock.date` | |
| stopwatch | yes | `stopwatch.*` | |
| unit conversion | yes | `convert.units` | units as words of the user's language |
| volume, brightness, sound mode, do not disturb | yes | `device.*` | system permissions as for a spoken request |
| web search in the browser | yes | `search.web` | the online research AI is not an action: it only delivers content |
| what is playing | yes | `music.playing` | |
| notifications: read / reply | yes | `notification.read`, `notification.reply` | a reply always asks "send?" first |
| flashlight on / off | yes | `flashlight.set` | |
| music: play / pause / next / previous | yes | `music.control` | |
| open an app | yes | `app.open` | several matches: the app answers `{"ok":false}` with the choices, the model asks |
| navigation | yes | `navigation.start` | |
| call | yes | `call.start` | contacts permission; several numbers: the app answers with the choices, the model asks |
| weather (day, place) | yes | `weather.show` | |
| calendar: read out | yes | `calendar.show` | read permission |
| calendar: create | yes | `calendar.event` | asks "write it?" first |
| task app: create | yes | `task.create` | task app set up |
| day overview | yes | `day.overview` | |
| battery | yes | `battery.show` | |
| calculator | yes | `calculator.compute` | digits and operators only |
| joke | yes | `joke.tell` | |
| school: next lesson, timetable, homework | yes | `school.*` | reads from the school app the user signed in to |
| knowledge question with web research | – | `research.ask` | the research service the user chose (Lumo); the answer is content, not an action |

**Gaps, stated on purpose.** These Iris functions are reached by the user's own words only; the model cannot call them as a
tool yet:

- **Translation and lyrics**: they need the existing one-time "may I send this to a lookup site?" consent, which only the
  Kotlin assistant holds (`Pending.Online`); no typed contract yet.
- **Anime tracker queries and list changes**: many query shapes read from a sentence frame (`heads`, `slots`); the anime
  list changes ask for a yes in Kotlin. No typed contract yet. (School: `school.next_lesson`, `school.timetable`,
  `school.homework`.)
- **Task app: read the tasks** (`tasks_list`) and **memory** (`memory_remember`, `memory_recall`): not in the registry yet
  (memory has its own review screen).
- **The phone's settings panels** (`system_settings`) and **song recognition** (`song_recognize`, opens another app).
- **Smalltalk** is answered locally or by the conversation AI, never as an action.
- **Alarm and reminder repeats on specific weekdays** ("montags und mittwochs"): only daily, weekdays and weekly.
- A calendar entry with a repeat, and an alarm with a date further than a year ahead.

Adding an action needs a registry entry with its risk, a description per language (`lang/tools`), the `act` of its executor
(or a branch in the app's `Phone::call`), a test against the real engine and tests for rejected and unavailable operations.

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
