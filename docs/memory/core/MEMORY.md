# Core runtime and windowing

Settled decisions and constraints for the core runtime substrate (`eqx_core`), native utilities and signals (`eqx_utils`), and windowing host (`eqx_window`).

## Memories

- [Runtime and event loop design](runtime-and-event-loop-design.md) -- agreed Option B runner architecture with RAII `AppSession`, landed A1 `eqx_core` substrate (`EventTracker`, `AppExit::merge`), landed A2 `winit`-free input (`eqx_utils::input`) and window (`eqx_window::events`) signals + `winit_event_bridge`, and landed A4 `WindowRunner` (in-loop teardown, minimized pause with lifecycle catch-up ticks, synthetic-press handling) / `PrimaryWindow` / non-blocking `WindowDisplay`, exhaustive `AppInitConfig`, and curated `wgpu`/`winit`-free `eqx_prelude` facade hiding built-in runners (updated 2026-12-20)
