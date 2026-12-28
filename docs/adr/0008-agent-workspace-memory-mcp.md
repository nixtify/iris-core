# 0008: A personal assistant: one model as the default; conversation, persona, workspace, memory and MCP

Status: accepted (2026-12-21). Builds on 0007 and replaces its model tiers and privacy switch. The plan with phases is
[`iris-android/docs/ROADMAP.md`](https://github.com/nixtify/iris-android/blob/main/docs/ROADMAP.md).

## Context

0007 turned actions into typed tools and added the agent loop. The features behind the tools are still those of a
command assistant: notes are short lines in one flat list, lists have no quantities or sections, memory is single facts
of 200 characters, other apps are reached through one-off contracts. The user wants an assistant that handles a request
with several parts, combines data from several features and writes its own answer, on the phone first.

## Decisions

1. **"Only AI" is the default mode.** Every request goes to the model; the Brain answers only without a connection, and
   the user is told. The other modes stay selectable and are not extended.
2. **A new capability is a tool for the model first.** A Brain label is optional and only for what has to work offline.
3. **Tools return data, the model writes the answer.** Hosts keep building cards from the data, not from the text.
4. **The workspace lives in the core's SQLite store** (`iris-store`), with FTS5 for search:
   - notes: nested folders, Markdown body without the 200 character limit, tags; tools shaped like file tools
     (tree, read, create, edit by replacing a passage, append, move, rename, search, delete);
   - lists: sections, items with quantity, unit, remark, position;
   - reminders: a link to a list, note or task, repeats, snooze.
   Markdown export and import is a host feature. The database stays the source of truth, because the phone's file
   access from Rust is slow and awkward, and search and links need an index anyway.
5. **Memory is files plus history,** after Hermes Agent and Anthropic's memory tool: a small profile that is always in
   the prompt (bounded), topic files read on demand, and the conversation history in SQLite with full-text search.
   The model maintains the files through tools; the user sees and edits every file. No vector search until an eval
   shows full-text search is not enough.
6. **Other apps are reached through MCP where they offer a server.** A new crate `iris-mcp` is a small client
   (initialize, tools/list, tools/call, ping over Streamable HTTP) on the existing `Http` callback; the host adds the
   token for that server's host only, as with model keys. A server's tools appear as a dynamic module and go through
   the same tool selection, validation and confirmation as built-in tools. A tool the user has not classified counts
   as changing something and asks first.
   We write the client ourselves instead of taking `rmcp`: the servers we target answer each JSON-RPC POST with a JSON
   body, and `rmcp` would bring tokio into a core whose transport belongs to the host. Revisit when a server needs
   SSE streams or OAuth.
7. **Where an app has no MCP server, its public provider is used** behind one adapter (Tasks.org `org.tasks.api` v0,
   read and write). No per-app special cases inside the agent.
8. **Quality is measured with a real model.** `iris-cli eval` runs scenarios (start data, sentence, expected end state)
   by hand and reports hit rate, tokens, cost and time to the first sentence per reasoning level. The deterministic specs stay the CI check.
9. **Other projects are inspiration and a quarry, not the base.** Iris already has the core, the agent and the
   modules. Ideas, and parts under MIT or Apache, are taken over and listed in `NOTICE.md`.
10. **Everything runs inside the app.** The core in the app's process, tools as native capabilities of the host. No
    Linux or Android VM and no coding agent on the phone. Only the language model is reached over an API; notes, lists,
    memory, history and persona stay on the device, and a request carries only the excerpt it needs.
11. **A turn is a stream of events,** not one question and one answer: `say` (text for the user, streamed), `step`
    (a tool started or finished), `ask`, `confirm`, `done`.
    - Before work of more than one step the model says in its own words what it is about to do. Both ways are
      supported, because models differ: text beside the tool calls, and a `say` tool for a sentence in the middle of
      the work.
    - Further updates only at the start of a new phase or when the plan changes, each naming a concrete result. Never
      one per tool call. A plain request gets its answer directly.
    - The loop has an inbox: what the user says while Iris works enters the conversation before the next model round,
      so she can answer, change the plan or stop after the running step.
    - Long work is a job with a live card and, on Android, a foreground service.
    There is no second model that chats while the first one works (decision 14).
    *Addendum (2026-12):* `say` and `step` are events (`Phone::agent_event`); `ask`, `confirm` and `done` are the end of
    a turn and stay its return value, because two ways to say the same could contradict each other. A sentence before the
    answer stays in the chat and is never replaced: it may have been spoken already. There are at most four in a turn, and
    they are not in the history of the next request. The short word for a step ("Homework") comes from the core, from the
    module's language data (`[steps]`), so that a new module brings its own.
12. **Personality is a persona pack,** data like language: `persona.md` (identity, style, what to avoid; first in the
    system instruction, after Hermes Agent's SOUL.md) and `persona.toml` (name, form of address, dials,
    later voice and avatar). No fixed sentences in AI mode; the template sentences stay for the Brain's offline
    replies only. The persona changes the tone, never the deed: tools, validation and confirmation decide what
    happens, and Iris never claims an action no tool confirmed. A pack describes its own dials, sliders with named
    steps that each add a sentence; the code knows none by name (package 1.13). Self-will is a dial of Iris with three
    steps. Rules for every pack stand after it in the instruction and come before it: name the data, use only real
    context, carry out what there is a tool for, and say a no, never fake it. Only a step marked `may_decline` lets her
    turn down a joke, a story or a role play, once.
13. **Memory is also written after the conversation.** Besides "remember this" and tool calls during a turn, a cheap
    model run after a conversation writes a dated diary entry and brings profile and topic files up to date. What was
    newly kept is shown with undo. A persona may read a relationship file (shared history, running jokes).
14. **One model runs the assistant.** One model slot (Qwen 4 35B A3B through Venice, no end-to-end encryption); the
    tiers of 0007 and the privacy switch are removed. The router's difficulty no longer picks a model, it picks the
    reasoning level: off for easy and normal requests, the lowest level the provider's catalog lists for hard ones,
    on for memory upkeep. The user can force "off" or a fixed level. Levels come from the catalog, never from code.
    "Automatic" becomes the default only after the eval shows it beats "off".
    *Addendum (2026-12):* the catalog lists the chosen model as one that thinks but has no levels, so for it there is
    only on and off. A model with levels gets its lowest one except `none` for hard requests; a model that thinks
    without levels is left to think as it does by itself (the request says nothing about it); a model that cannot think
    is never told anything. Small talk and short answers count as a difficulty of their own, "talk": they go to the
    model like hard requests and are answered without thinking. That the chosen model really thinks when nothing is said
    is not verified yet: only a real run can show it. Until the eval has decided, the app's default is off.
15. **Research is the one tool with its own model.** `research.ask` starts a separate model call with web search and
    citations in its own context, waits, and returns the answer with its sources as data; the assistant words the
    reply. The research model is a setting (the same model by default, a stronger one, or Lumo). Search context never
    enters the conversation.
16. **Context has budgets.** Persona, profile, conversation, tools and tool results each have a limit. Past a
    threshold the older part of a conversation is condensed and the last turns stay verbatim; after a pause a new
    conversation starts with profile and the last diary entry only. Memory is condensed over time (diary: days, then
    weeks, then months; capped topic files are rewritten shorter), automatically after a conversation and by a button
    with before, after and undo. Verbatim history stays on the device and costs nothing until it is searched.
17. **The persona has a fixed core and a moving disposition.** `persona.md` is written by the user only: no tool
    writes it and memory upkeep does not read it. The disposition is a small bounded state (a few values and a few
    sentences) that follows how the user treats Iris; only the run after a conversation changes it, one step at most,
    and it drifts back to its baseline. The pack sets the bounds. It colours the tone and never withholds work beyond
    what the chosen steps of the dials allow. The user sets the dials, no tool does. Packs can be imported and exported.

## Consequences

- `module.toml` needs an argument kind for a list of objects, so one call can add many list items.
- Old notes, lists and memory facts are migrated; the old tools are removed, not kept beside the new ones.
- Tool results, notes and memory excerpts reach the model; masking of contacts and places stays with the host.
- `Tier`, `TierChoice`, `Models` and `private_only` have left `iris-agent`; settings and FFI shrank accordingly.
- The Brain's training data no longer has to cover every feature.
- The FFI gets an event stream for a turn and a way to hand in a message while a turn runs.
- Not decided here: autonomy (routines, summaries without a request), the avatar and expressive voice, the desktop,
  Iris as an MCP server.
