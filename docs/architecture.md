# Equivarx Architecture

How Equivarx is put together now: crate responsibilities, dependency direction, ownership, the frame and data flow, and the rules that span crates. This file records only what a design decision changes. Detail that a routine change could make false belongs in the code's own docs, such as the `//!` comment at the top of a crate's `lib.rs`.

This file is the single source of the Claude artifact [Equivarx Architecture](https://claude.ai/artifact/QKnctCjbi8ZRx6FXc9hbfh), which renders it. Revise it in the same change as any design decision that alters what it describes, and check it at each roadmap stage's Close step; after editing it, republish the artifact. Its git history is the record of how the architecture changed, and plans live in `docs/roadmap/`.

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
| `eqx_prelude` | Gathers each crate's curated prelude and re-exports engine crates as named modules (`core`, `utils`, `window`) |
| `eqx_core` | Core runtime substrate: `App`, `AppContext`, `Module` lifecycle, pluggable `Runner` (default headless), access-controlled singleton resources, exact-once broadcast events, `FrameTime`, `AppExit`, and `IoRuntime` |
| `eqx_window` | Window, `winit`-free window/cursor-capture events and private `winit` translation bridge, GPU device and surface, the render loop, and basic rendering (camera, meshes, textures, asset loading) |
| `eqx_utils` | `winit`-free shared utilities: engine-native keyboard/mouse events, persistent `KeyboardState` and `MouseState` resources, and shader/asset path macros |
| `eqx_render` | Reserved for deeper rendering algorithms such as mist; holds no code yet |

wgpu provides the GPU API, winit the window and its events, and glam the math.

## Ownership

`App` owns the registered `Module`s, `AppContext`, the frame clock, and a pluggable `Runner` (defaulting to `HeadlessRunner`) as sibling fields, passing `&mut AppContext` into module hooks without interior mutability or direct module-to-module access. `AppContext` owns the core async I/O runtime (`IoRuntime`, backed by Tokio), `FrameTime`, private access-controlled singleton resources, and a private double-buffered broadcast event bus. `WindowDisplay` is currently the only rendering module: in `Module::init` it runs winit's blocking event loop with an internal `ApplicationHandler` that creates a shared (`Arc`) window on resume and a single `State` struct owning the window handle, the GPU device and `'static` surface, the render pipeline, the scene, the camera and the keyboard state, emitting `AppExit::Success` when the window closes. No other crate holds GPU objects.

## Frame and data flow

```mermaid
flowchart TD
    run["App::run starts WindowDisplay"] --> events["winit event loop<br/>returns when the window closes"]
    events -->|key event| input["keyboard state"]
    events -->|redraw| update["update<br/>camera from keyboard state"]
    input -.-> update
    update --> render["render<br/>one forward pass, then present"]
```

`App::run` runs each module's `setup` in registration order, hands off to the active `Runner` (default `HeadlessRunner`), which calls `init_modules` and ticks `update` until `AppExit`, and then runs `shutdown` in reverse registration order. Until Stage 0 A4 introduces `WindowRunner`, `WindowDisplay` runs winit's event loop inside `init` and emits `AppExit::Success` when the window closes. Key events update the keyboard state. Each redraw moves the camera from that state, uploads the camera matrix, and draws the scene in one forward render pass. Shaders are read from the source tree at run time, and models and textures from Cargo's build output folder (`OUT_DIR`).

## Rules that span crates

- Users of the engine reach it only through the root package, which re-exports `eqx_prelude`.
- Deep rendering algorithms such as mist go in `eqx_render`; window and device setup stay in `eqx_window`.
- Default to keeping single-use code with its caller rather than extracting or merging over superficial similarity; propose any upfront shared abstraction to the owner first (`docs/memory/arch/avoid-premature-abstraction.md`).

## Structural limits

What the current design does not support, measured against the rendering roadmap's rules.

- `WindowDisplay::init` still holds winit's blocking event loop until Stage 0 A4 moves windowing into `WindowRunner`, so modules registered alongside `WindowDisplay` do not tick during windowed execution yet.
- The renderer is not a function of a per-frame description: device, surface, pipeline, scene and camera are one struct, with no headless path and no pass list.
- Shaders and assets are located through paths on the machine that built the code, and the example runs only with `OUT_DIR` set by hand.
- `eqx_render` holds no code.

The next design change is Stage 0, the bench, in `docs/roadmap/rendering.md`.
