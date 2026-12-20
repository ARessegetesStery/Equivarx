# AGENTS.md

This file is the shared project-wide guidance for all coding-agent sessions working in this repository (Claude Code, Antigravity / Gemini, and other harnesses). Harness-specific overrides live in `CLAUDE.md` (Claude Code) and `GEMINI.md` (Antigravity / Gemini). Where a rule names a mechanism rather than a concrete command, use the equivalent mechanism your harness provides.

## Repository layout

Equivarx is a Rust game engine: a Cargo workspace whose root package `equivarx` re-exports `eqx_prelude::prelude::*` (the curated everyday types from `eqx_core`, `eqx_utils`, and `eqx_window`, plus `AppInitConfig` / `AppMode`) along with the curated `wgpu`/`winit`-free `prelude`, `core`, `utils`, and `window` facade modules. Rendering goes through wgpu and windowing through winit. Equivarx is heavily developed by agents, so treat it as your own repository and maintain it properly.

- `AGENTS.md` -- this file, the shared project instructions for all harnesses.
- `CLAUDE.md` -- Claude Code-specific instructions; imports `AGENTS.md` and `docs/memory/MEMORY.md`.
- `GEMINI.md` -- Antigravity / Gemini-specific instructions, loaded alongside `AGENTS.md`.
- `crates/` -- the workspace's library crates: `eqx_core` (core runtime substrate: `App`, `AppContext`, `Module`, `Runner`, resources, events, frame clock, `AppExit`, `IoRuntime`), `eqx_window` (windowed `WindowRunner` host, `WindowConfig`, `PrimaryWindow`, native window/cursor-capture events, `winit` event bridge, non-blocking `WindowDisplay`, GPU and render loop), `eqx_utils` (`winit`-free native input events, persistent `KeyboardState`/`MouseState`, and legacy shader/asset path macros), `eqx_render` (reserved for deeper rendering algorithms) and `eqx_prelude` (top-level `AppInitConfig` startup builder and curated `wgpu`/`winit`-free facade re-exports). `docs/architecture.md` describes their responsibilities, dependencies and runtime flow.
- `src/lib.rs` -- the root package `equivarx`, which re-exports `eqx_prelude`.
- `examples/hello_cube/` -- the example binary, which launches a windowed `App` via `AppInitConfig` running an example-local `EscapeExit` module alongside `WindowDisplay`. Its build script copies `assets/` into Cargo's `OUT_DIR`, where `eqx_window` loads them from at run time.
- `shaders/` -- WGSL shaders, read from disk by path at run time.
- `assets/` -- textures (`assets/texture/`), models (`assets/cube/`) and images the repository itself uses (`assets/_repo/`).
- `docs/` -- `architecture.md` is the design-level description of the current architecture and the single source of a published Claude artifact; `architecture.html` is the template of that artifact's page, which embeds and renders it (see the working rules). `memory/` holds the project memory (below). `roadmap/` holds living development plans, revised in place: `rendering.md` is the rendering roadmap (with per-stage task trackers under `roadmap/rendering/`, starting with `stage-0.md`), and `engine.md` is the engine roadmap. `lodestar/` holds the point-in-time records the `lodestar` skills write at their default paths -- dated specs, plans, handoffs, reports and wrap-ups: cite them by dated filename and never rewrite them to match later work. Run ledgers are not tracked: they live under `Temp/lodestar/`, and a run's tracked record is its report or wrap-up under `docs/lodestar/` plus its memory entry.
- `Temp/` -- gitignored scratch.
- `.github/workflows/build.yml` -- CI: `cargo check` on Windows, Linux and macOS (root package only), plus the format, lint and doc checks below on Linux.

## Verification

Run everything from the repo root. This section names the entry points, not what any of them currently returns.

- Build: `cargo check --workspace`
- Format: `cargo fmt --all --check`
- Lints: `cargo clippy --workspace --all-targets -- -D warnings`
- Docs: `cargo doc --no-deps --workspace --document-private-items`, with `RUSTDOCFLAGS` set to `-D warnings`
- Tests: `cargo test --workspace`
- Example: `cargo run -p hello_cube`, which opens a window when `OUT_DIR` is set

## Coding conventions

- Formatting is rustfmt's, at its defaults. Lints are the compiler's and clippy's defaults plus those in the root `Cargo.toml`'s `[workspace.lints]`, which every package inherits.
- Acronyms follow Rust's convention and are word-cased inside type names (`IpcModel`, `BvhNode`).
- Treat compiler and clippy diagnostics as design feedback: fix the cause rather than quieting the diagnostic. Do not reach for `#[allow]`, `.clone()`, `Arc<Mutex<_>>`, `Rc<RefCell<_>>`, `unsafe` or a lifetime parameter merely to make an error go away. Where one of them is the right design, say why: `#[expect(..., reason = "...")]` for a lint, `// SAFETY:` for `unsafe`, a comment otherwise. When the borrow checker resists a design, raise it as a design question instead of working around it.

## Project memory

Durable, cross-session project knowledge lives in `docs/memory/` (git-tracked, so it travels with the repo across machines, fresh checkouts, and different agent harnesses) in a two-level category layout (`arch/`, `core/`, `rendering/`, plus future subsystems as they form). `docs/memory/MEMORY.md` is the root index listing each category and its `MEMORY.md`; each category's `MEMORY.md` lists one line per memory, and each detail file holds the finding.

Ensure `docs/memory/MEMORY.md` is loaded at the start of every session -- automatically where the harness imports it, or by reading it as your first action otherwise. Before starting work in a category, read `docs/memory/arch/MEMORY.md` and the relevant category's `MEMORY.md`, then read individual `docs/memory/<category>/<slug>.md` files on demand.

To write a new memory: create `docs/memory/<category>/<short-kebab-slug>.md` holding one coherent topic or tightly coupled decision set (a single rule, finding, or subsystem design -- never unrelated topics or multiple stages bundled together) with the frontmatter below, then add a matching one-line pointer under `## Memories` in `docs/memory/<category>/MEMORY.md` (a list item that links the file by its bare filename and ends with a short hook). Only create a new category subfolder (and add it to `docs/memory/MEMORY.md`) when a distinct subsystem actually begins accumulating memories.

```markdown
---
name: <short-kebab-slug>
description: <one-line summary, used to judge relevance during recall>
metadata:
  type: user | feedback | project | reference
---

<The fact. For feedback and project entries, add **Why:** and **How to apply:** lines. Link related memories with [[their-slug]].>
```

Memory types: `user` (who the user is: role, expertise, preferences), `feedback` (how I should work, with the reason why), `project` (ongoing work, goals, or constraints not derivable from code or git history), `reference` (pointers to external resources: URLs, dashboards, tickets). Convert relative dates to absolute. Before adding, check for an existing file that already covers the fact and update it instead of duplicating; delete memories that turn out to be wrong. Do not record what the repo already captures (code structure, past fixes, git history, this file) or what only matters to a single conversation.

## Project-wide working rules

- In conversation, lead with the verdict or the load-bearing facts, with a brief explanation of it. Only make necessary explanations, and explain succinctly. Over-explaining, or providing too much supporting detail I did not request costs me more to read than it gains me.
- Do not touch git. I will do the committing myself, after a review pass.
- Never dispatch more than 3 concurrent subagents or active workers. Never spawn nested agents (if you are a subagent or worker, you are NOT allowed to spawn other subagents or helpers).
- In-session builds ARE permitted. Where a toolchain is available, prefer to build and run to verify a change rather than leaving it unbuilt. This does not relax the git rule above.
- When writing comments or printing messages, avoid using unicode characters as they will cause trouble in IDE display.
- When writing markdown files, do not use newline characters within paragraphs. There is no per-line character limit.
- Whenever you add, remove, rename, or change something a doc describes or indexes, update that doc in the same change. ADDING a new file counts, not only editing an existing one. The doc that indexes code is this file (`AGENTS.md`; structure and conventions). Update the project memory only when a completed change settles a cross-session design decision, constraint, or rejected alternative that the code and docs do not already capture; skip it for self-explanatory refactors or incremental steps of an unfinished restructure.
- `docs/architecture.md` describes the architecture at the level a design decision changes: crate responsibilities, dependency direction, ownership, frame and data flow, and the rules that span crates. A sentence that a routine change could make false belongs in the code's own docs, such as a crate's `//!` comment, not there. Revise it in the same change as any design decision that alters what it describes, and check it at each roadmap stage's Close step. It is the only source of the architecture artifact, whose link is at its top; `docs/architecture.html` is only the page template that renders it and holds no architecture content. See `CLAUDE.md` / `GEMINI.md` for publishing the artifact.
- Keep this file as rules and current structure only: state what the code does NOW, never how it got there. No rationale, no milestone narration, no "formerly / was removed / now always", and no dates in prose. Citing a dated filename under `docs/lodestar/` is fine and is the preferred pointer. Reasons belong in the code comment or docstring they govern; history belongs in the project memory and those records.
- When explaining anything in conversation, be conceptual and intuitive, assuming I have no document open: do not lean on a pointer I cannot resolve mid-discussion (a register ID, a report or spec section, a task number), though naming a code symbol or config key is fine with a word on what it is, and a citation appended AFTER the explanation is welcome. When reporting numbers from a run, summarize qualitatively first -- saying plainly when a result is null, partial or negative -- then give the concrete numbers with an intuitive explanation of what each represents. This governs how work is COMMUNICATED, not how it is grounded: read the record as rigorously as ever, just do not make me read it to follow you. Conversations only -- in reports, write rigorously and ground every conclusion with concrete references and numbers.
- Scratch material that project documentation cites -- a script, a data file or a text record (note, report, review) -- must not stay in gitignored `Temp/`: move it, with the scripts it imports, to the tracked `test_scratches/` folder at the path it had under `Temp/`, and cite it by that tracked path. Run outputs, builds, logs and ledgers stay machine-local, and an item over 20 MB is not moved but reported to the owner. A living document that cites an item left in `Temp/` says it is machine-local. Store tracked scratch material under `test_scratches/<category>/`, matching the category subfolders under `docs/memory/`.
- For testing/verification scripts, write in toplevel `Temp/` folder instead of user-wide Local/Temp/, so that all modifications are confined to this repository.
- A periodic check of running jobs (such as the every-45-minute check) runs on a chained one-shot timer -- a background wait whose completion notification triggers the check, re-armed at every check -- never on a recurring scheduler job. Confirm no timer is already pending before arming or re-arming. After every compaction, confirm a timer is pending and start one if there is none.
- Prefer INLINE implementation when the main agent already holds the context and the task is mechanical and bounded in output; reach for a subagent or worker when the work is output-heavy (headless runs, sweeps, suites), context-light, independent or parallelizable -- otherwise delegation just re-establishes context for no gain. When dispatching "cold" or "adversarial" review, always dispatch an agent to avoid bias from existing context. When a user instruction conflicts with this, state the tradeoff in one line and ask for confirmation instead of silently complying or overriding.
