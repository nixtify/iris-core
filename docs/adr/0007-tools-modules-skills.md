# 7. Native tool calling, modules and skills

**Decision.** Iris moves from the JSON plan of contract v2 to native tool calling.

- Every action is a **tool**: name, description, JSON schema of its arguments (generated from Rust types), a risk level and the host capabilities it needs. The same tool serves three callers: the LLM, the local fast path (brain and grammar) and the UI.
- The core keeps validating before any side effect. Executors get checked, typed arguments; nothing is said again as a sentence of the grammar.
- Features become **modules** (one crate each under `modules/`), chosen per platform by a profile (`mobile`, `desktop`, `server`).
- How the assistant should use tools is written as **skills** in the open Agent Skills format (a folder with `SKILL.md`). The model sees names and descriptions and loads a skill when it needs it. A new skill is a new folder, no code.
- One agent loop (`iris-agent`, Rust) serves Android and a future desktop host: OpenAI-compatible providers with tools and streaming, model tiers, a router, confirmation for risky tools, memory, a privacy filter, Venice E2EE as a provider.
- Platforms offer capabilities through one generic call (`host.call(capability, json)`), so a new Android capability needs no FFI change (keeps docs/adr/0006).
- On the desktop, OpenCode is the model and agent layer: Iris offers its capabilities to OpenCode as an MCP server and adds voice, overlay, local reflexes and confirmations on top.

**Why.** Prompted JSON plans perform worse than native function calling with schemas and a validator, and re-saying actions as sentences loses information. Home Assistant (intents as LLM tools, local-first matching), Google's Mobile Actions (function schemas, small model for easy commands, larger model for hard ones) and Rust agent cores bound to Kotlin through UniFFI follow the same shape. A per-tool FFI entry was the main maintenance cost reported by such a project.

**Consequences.** `actions/actions.toml` becomes the source of the modules' tool schemas. `plan::route` becomes the mode logic of the router. Android modes: Local, Balanced, AI first, Almost only AI (only the simplest single commands stay local, judged by difficulty, not topic), Only AI. Speech recognition and synthesis leave the Android app; it uses the system's and other apps' services. Models without tool support get a parsed text format as a fallback, not as the main path.

**Amendment (2026-12): what was built, and where it differs from the decision above.**

- **Modules are directories of data, not crates.** `modules/<id>/` holds `module.toml` (actions, arguments, risk, needed capabilities, profile, the local network's labels), `lang/<code>.toml` (tool and argument descriptions, label words), `specs.toml` (example sentences with the expected tool calls) and optionally `SKILL.md`. `crates/iris-core/build.rs` compiles every such directory into the engine; nothing else lists them, and a test proves a new directory is found without touching another file. The executors stay where they were: `exec = "skill:<id>"` runs a skill of `iris-skills`, `exec = "host"` hands the checked call to the app. A crate per module would have spread one executor per crate with no gain: the code a module needs is small and shared.
- **The source of the tool schemas is `modules/*/module.toml`**, not `actions/actions.toml` (removed) and not Rust types. `crates/iris-core/src/tool.rs` turns the argument specs into JSON schemas; the core validates every call against the same specs before any side effect.
- **The host call is `Phone::call(action, json)`** with the action id (such as `call.start`), not a capability name; `Phone::has_capability` decides which tools are offered at all. Return formats per action are in `docs/AI_INTEGRATION.md`.
- **Language words leave Rust.** The labels of the local network (headings and names for questions back, the context phrase the network was trained on) are in the modules; the fallback's sentences and question words are in the language packs.
- **Venice end-to-end encryption is dropped** as a provider: its models offer no native tool calls, and Iris uses Venice's private (non-E2EE) models instead. Removing its code (`iris-cloud` with `dcap-qvl`, the Android CMake part, `docs/VENICE_E2EE.md`) is decided and still open.
- `plan::route` was replaced by `iris_agent::router`; the JSON plan of contract v2 was removed.
- **Only the likely tools are sent** (`iris_agent::select`): the base modules, the modules of the local network's likeliest labels and `load_module` for the rest, instead of every tool (about 85 % fewer input tokens). A module's `SKILL.md` goes with its tools (`iris_agent::guidance`): in the system instruction for the modules offered from the start, in the result of `load_module` for the others. The model does not pick skills by name.
- **Streaming** is built: each model reply arrives as server-sent events through `Http::stream`, and `Phone::agent_event` shows the text so far and the steps (0008, decision 11).
- **Names can be hidden** from the model (`iris_agent`, `veil.rs`; docs/AI_INTEGRATION.md): the app sends what is private with the request, and the loop replaces it on the way out and back.
- **Not built yet:** the text fallback for models without tool support.

**Superseded in part (2026-12):** [0008](0008-agent-workspace-memory-mcp.md) replaces the model tiers and the privacy switch of this decision with one model slot whose reasoning level follows the request.
