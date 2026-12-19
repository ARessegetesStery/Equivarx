# Core runtime and windowing

Settled decisions and constraints for the core runtime substrate (`eqx_core`), native utilities and signals (`eqx_utils`), and windowing host (`eqx_window`).

## Memories

- [Runtime and event loop design](runtime-and-event-loop-design.md) -- agreed Option B runner architecture, landed A1 `eqx_core` substrate (`App`, `AppContext`, explicit `Resource`/`Event` markers, 3-tier `ResourcePermission`, `collect_events`, `FrameTime`, `AppExit`), landed A2 `winit`-free input (`eqx_utils::input`) and window (`eqx_window::events`) events plus host-driven `KeyboardState`/`MouseState`/`CursorCaptureState` and `winit_event_bridge`, curated facade + `#[non_exhaustive]` boundary, stateful `Module` restraint, and A4 `WindowRunner` pending spec (updated 2026-12-18)
