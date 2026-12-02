# Core runtime and windowing

Settled decisions and constraints for the core runtime substrate (`eqx_core`), native utilities and signals (`eqx_utils`), and windowing host (`eqx_window`).

## Memories

- [Runtime and event loop design](runtime-and-event-loop-design.md) -- agreed Option B runner architecture, `eqx_core` substrate (`AppContext`, `Resources`, cursor-based `Events`, `FrameTime`, `AppExit`), stateful `Module` restraint, and native signal boundary pending per-task design specs (2026-12-01)
