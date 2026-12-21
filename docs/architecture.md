# Equivarx Architecture

How Equivarx is put together now: crate responsibilities, dependency direction, ownership, the frame and data flow, and the rules that span crates. This file records only what a design decision changes. Detail that a routine change could make false belongs in the code's own docs, such as the `//!` comment at the top of a crate's `lib.rs`.

Revise this file in the same change as any design decision that alters what it describes, and check it at each roadmap stage's Close step. Its git history is the record of how the architecture changed, and plans live in `docs/roadmap/`.

## Crates

Arrows point from a crate to the crates it depends on, as declared in each `Cargo.toml`.

```mermaid
flowchart TD
    hello_cube["hello_cube<br/>example binary"] --> equivarx["equivarx<br/>root package"]
    equivarx --> eqx_prelude["eqx_prelude<br/>re-exports"]
    eqx_prelude --> eqx_window["eqx_window<br/>window, GPU, render loop"]
    eqx_prelude --> eqx_utils["eqx_utils<br/>native input, path macros"]
    eqx_prelude --> eqx_core["eqx_core<br/>core runtime substrate"]
    eqx_window --> eqx_utils
    eqx_window --> eqx_core
    eqx_utils --> eqx_core
    eqx_render["eqx_render<br/>reserved, no code"]
```

| Crate | Responsibility |
|---|---|
| `hello_cube` | Example binary that runs the engine through `App` |
| `equivarx` | Root package: the engine's public API, re-exported from `eqx_prelude` |
| `eqx_prelude` | Assembles the curated `wgpu`/`winit`-free public facade (`core`, `utils`, `window`, `prelude`) and top-level `AppInitConfig` startup builder |
| `eqx_core` | Core runtime substrate: `App`, `AppContext`, `Module` lifecycle, pluggable `Runner` (default headless), access-controlled singleton resources, exact-once broadcast events, `FrameTime`, `AppExit`, and `IoRuntime` |
| `eqx_window` | Windowed host (`WindowRunner`, `WindowConfig`, `PrimaryWindow`), `winit`-free window/cursor-capture events and private `winit` translation bridge, non-blocking `WindowDisplay`, GPU device and surface, and basic rendering (camera, meshes, textures, asset loading) |
| `eqx_utils` | `winit`-free shared utilities: engine-native keyboard/mouse events, persistent `KeyboardState` and `MouseState` resources, and shader/asset path macros |
| `eqx_render` | Reserved for deeper rendering algorithms such as mist; holds no code yet |

wgpu provides the GPU API, winit the window and its events, and glam the math.

## Ownership

`App` owns the registered `Module`s, `AppContext`, the frame clock, and a pluggable `Runner` (defaulting to `HeadlessRunner`, or `WindowRunner` when built via `AppInitConfig::windowed`) as sibling fields, passing `&mut AppContext` into module hooks without interior mutability or direct module-to-module access. `AppContext` owns the core async I/O runtime (`IoRuntime`, backed by Tokio), `FrameTime`, private access-controlled singleton resources, and a private double-buffered broadcast event bus. `App::run` hands the active `Runner` a scoped RAII `AppSession` whose `Drop` runs reverse-order module `shutdown`. In windowed mode, `WindowRunner` owns `winit`'s `EventLoop`, creates the primary `Arc<Window>` on resume, inserts `Runner`-owned `ReadOnly` `PrimaryWindow`, `KeyboardState`, `MouseState`, and `CursorCaptureState` resources, and during exit removes `PrimaryWindow`, drops `AppSession` (shutting down `WindowDisplay` and releasing `wgpu::Surface<'static>`), and drops its `Arc<Window>` while the event loop is still dispatching so the OS window is destroyed before `App::run` finishes. `WindowDisplay` is a normal non-blocking `Module` owning a `State` struct (GPU device, `'static` surface, render pipeline, scene, and camera) created in `init`, rendered per `update`, and dropped in `shutdown`. No other crate holds GPU objects.

## Frame and data flow

```mermaid
flowchart TD
    run["AppInitConfig::build -> App::run"] --> runner["WindowRunner (winit event loop)"]
    runner -->|OS events via bridge| signals["Native events + KeyboardState / MouseState"]
    runner -->|RedrawRequested| tick["AppSession::tick (modules in order)"]
    signals -.-> tick
    tick --> display["WindowDisplay::update (camera + forward pass + present)"]
    tick --> post["Runner post-tick (CursorCaptureRequest + clear_transitions)"]
```

`App::run` runs each module's `setup` in registration order and hands a scoped `AppSession` to the active `Runner`; dropping `AppSession` runs `shutdown` in reverse registration order (either inside the runner's active event loop before OS teardown, or automatically when `Runner::run` returns). In windowed mode, `WindowRunner` runs `winit`'s event loop, inserts `PrimaryWindow` and input/capture resources on first resume, and calls `init_modules`. Between redraws, `WindowRunner` translates OS window and focused raw-mouse events into native broadcast events and persistent `KeyboardState`/`MouseState` resources. On each redraw, `WindowRunner` drives `AppSession::tick`, applies the latest `CursorCaptureRequest` to the OS window, clears per-frame input transitions, and begins in-loop teardown on `AppExit` (or immediately on OS close when `close_on_request` is enabled). During `AppSession::tick`, `WindowDisplay` resizes its swapchain on `WindowResized`, updates the camera from `KeyboardState`, and draws the scene in one forward render pass. Shaders are read from the source tree at run time, and models and textures from Cargo's build output folder (`OUT_DIR`).

## Rules that span crates

- Users of the engine reach it only through the root package, which re-exports `eqx_prelude`'s curated `wgpu`/`winit`-free submodules (`core`, `utils`, `window`, `prelude`) and `AppInitConfig`; workspace-internal plumbing (such as built-in runners and raw window/GPU handles) stays omitted from `eqx_prelude`.
- Deep rendering algorithms such as mist go in `eqx_render`; window and device setup stay in `eqx_window`.
- Default to keeping single-use code with its caller rather than extracting or merging over superficial similarity; propose any upfront shared abstraction to the owner first (`docs/memory/arch/avoid-premature-abstraction.md`).

## Structural limits

What the current design does not support, measured against the rendering roadmap's rules.

- The renderer is not a function of a per-frame description: device, surface, pipeline, scene and camera are one struct, with no headless rendering path and no pass list.
- Shaders and assets are located through paths on the machine that built the code, and the example runs only with `OUT_DIR` set by hand.
- `eqx_render` holds no code.

The next design change is Stage 0, the bench, in `docs/roadmap/rendering.md`.
