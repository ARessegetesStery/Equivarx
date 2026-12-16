# Core runtime and windowing

Settled decisions and constraints for the core runtime substrate (`eqx_core`), native utilities and signals (`eqx_utils`), and windowing host (`eqx_window`).

## Memories

- [Runtime and event loop design](runtime-and-event-loop-design.md) -- agreed Option B runner architecture and landed A1 `eqx_core` substrate (`App`, encapsulated `AppContext`, explicit `Resource`/`Event` markers, 3-tier `ResourcePermission`, `collect_events`, `FrameTime`, `AppExit`), curated `wgpu`/`winit`-free facade submodules + `#[non_exhaustive]` boundary, stateful `Module` restraint, and tick-snapshot-ready native signal boundary pending A2/A4 specs (updated 2026-12-16)
