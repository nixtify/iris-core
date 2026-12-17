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

**Amendment (2026-12).** Venice end-to-end encryption is dropped as a provider: its models offer no native tool calls, and Iris uses Venice's private (non-E2EE) models instead. `plan::route` was replaced by `iris_agent::router`; the JSON plan of contract v2 was removed. Streaming and the text fallback for models without tool support are not built yet.
