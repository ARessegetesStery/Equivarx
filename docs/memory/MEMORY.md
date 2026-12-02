# Project memory index

Equivarx's durable, cross-session project memory lives under `docs/memory/` in a two-level structure modeled by category. This root index loads at the start of every session (auto-imported by `CLAUDE.md`, read at session start in other harnesses). It introduces each category and points to that category's own `MEMORY.md`, which holds one line per memory and is read on demand.

Before starting work in a category, read `arch/MEMORY.md` and the relevant category's `MEMORY.md`, then open individual detail files as needed.

## Categories

- **Architecture, direction, and working rules** (`arch/`) -- engine direction, owner rules (such as avoiding premature abstraction), documentation and memory conventions, and content authoring policy. Index: [arch/MEMORY.md](arch/MEMORY.md)
- **Core runtime and windowing** (`core/`) -- `eqx_core`, `eqx_utils`, and `eqx_window` runtime architecture: runner and event-loop ownership, module lifecycle, shared state, messaging, timing, and replay/input injection. Index: [core/MEMORY.md](core/MEMORY.md)
- **Rendering** (`rendering/`) -- rendering roadmap priorities, graphics design decisions, and measured findings across rendering stages. Index: [rendering/MEMORY.md](rendering/MEMORY.md)
