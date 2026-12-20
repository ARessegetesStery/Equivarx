# Stage 0 / A4: Windowed Host and Non-Blocking Display -- Design Spec

Date: 2026-12-19
Task: Stage 0, Task A4 (`docs/roadmap/rendering/stage-0.md`)
Status: Approved (2026-12-19)
Standalone document: None owed -- this spec and the resulting code and tests are the complete record.

## 1. Goal

Move `winit`'s blocking event loop out of `WindowDisplay` into a dedicated `WindowRunner` inside `crates/eqx_window` so `WindowDisplay` runs as a normal non-blocking `Module` alongside sibling modules, expose a shallow top-level startup configuration (`AppInitConfig`) in `crates/eqx_prelude` selecting windowed or headless execution, and replace wholesale crate re-exports in `crates/eqx_prelude/src/lib.rs` with curated `wgpu`/`winit`-free facade submodules so internal window and GPU plumbing cannot leak through `equivarx`.

## 2. Context

`crates/eqx_window/src/window_display.rs` currently implements `Module` for `WindowDisplay` by creating `winit::event_loop::EventLoop` and running `event_loop.run_app(...)` inside `Module::init`, then emitting `AppExit::Success` when the window closes. Because `init` blocks until exit, `App::tick` never runs and no other module can tick alongside `WindowDisplay`. `State` inside `window_display.rs` owns `Arc<winit::window::Window>`, `wgpu::Surface<'static>`, `wgpu::Device`, `wgpu::Queue`, rendering state, and a private `KeyboardState`, and hardcodes `Escape` and `WindowEvent::CloseRequested` to exit.

`crates/eqx_core/src/app.rs` and `crates/eqx_core/src/runner.rs` already implement the pluggable `Runner` host (`App::with_runner`, `App::with_clock`, `App::init_modules`, `App::tick`, `App::exit_status`, `App::module_count`, `ResourceOwner::Runner`). `crates/eqx_utils/src/input.rs` and `crates/eqx_window/src/events.rs` already provide `winit`-free input and window `Event` and `Resource` types, and `crates/eqx_window/src/winit_event_bridge.rs` already implements all `winit` 0.30 translators (8 of which carry temporary `#[cfg_attr(not(test), expect(dead_code, reason = "wired into WindowRunner in Stage 0 A4"))]`). `crates/eqx_prelude/src/lib.rs` currently exposes `pub use eqx_core as core;`, `pub use eqx_utils as utils;`, and `pub use eqx_window as window;`, which leaks every `pub` item from internal crates onto `equivarx` (`src/lib.rs`). `examples/hello_cube/src/main.rs` calls `App::init().add_module(WindowDisplay::default()).run()`.

Standing contracts govern this work: `AGENTS.md`, `docs/architecture.md`, `docs/memory/core/runtime-and-event-loop-design.md`, and `docs/memory/arch/avoid-premature-abstraction.md`. `eqx_core` and `eqx_utils` must stay `winit`- and `wgpu`-free. Pre-existing warnings and formatting drift exist in untouched `crates/eqx_window/src/{primitives,resource}.rs` and `examples/hello_cube/build.rs`.

## 3. Architecture

`eqx_window` owns `WindowRunner`, `WindowConfig`, and `PrimaryWindow`; `WindowDisplay` becomes a standard non-blocking `Module` consuming `PrimaryWindow`, `WindowResized`, and `KeyboardState` from `AppContext`. `eqx_prelude` sits above `eqx_core`, `eqx_utils`, and `eqx_window` and provides `AppInitConfig`, whose `.build()` dispatches downward into `eqx_core::app::App` and `eqx_window::WindowRunner` without creating any cyclic dependency. `eqx_prelude` replaces wholesale crate re-exports with explicit curated `pub mod` allowlists hiding both built-in runners and all `winit`/`wgpu` handles.

Open design decisions, ordered most-expensive-to-reverse first:

- **Curated `eqx_prelude` facade hiding built-in runners:** `eqx_prelude` explicitly lists every re-exported item under `core`, `utils`, and `window`, omitting `HeadlessRunner`, `WindowRunner`, and `eqx_utils` legacy macros while retaining `core::runner::Runner` and `App::with_runner` for custom runners. Callers get one canonical startup entry point (`AppInitConfig`), and internal `wgpu`/`winit` plumbing cannot leak to `occ`. *Alternative:* export `HeadlessRunner` and `WindowRunner` alongside `AppInitConfig`.
- **Exhaustive startup config (no `#[non_exhaustive]`):** Reserve `#[non_exhaustive]` strictly for open-ended match enums like `KeyCode`. Exhaustive `AppInitConfig`, `AppMode`, and `WindowConfig` with `Default` allow `..Default::default()` updates while letting the compiler flag explicit field lists when shapes change. *Alternative:* mark startup configs `#[non_exhaustive]` and require builders.
- **Single `PrimaryWindow` resource with `pub(crate)` handle:** `WindowRunner` inserts one `Runner`-owned `ReadOnly` `PrimaryWindow` resource with public `winit`-free queries (`inner_size`, `width`, `height`, `scale_factor`, `is_focused`) and `pub(crate) fn winit_window(&self) -> &Arc<winit::window::Window>`, then removes `PrimaryWindow` before `Runner::run` returns so the OS window is destroyed before `App::run` finishes. *Alternative:* split public `WindowState` and internal `WindowHandle` resources now, or leave `PrimaryWindow` alive until `App` drops.
- **Physical pixels, immediate close, and latest-wins batching:** `WindowConfig` uses `winit::dpi::PhysicalSize` to match `WindowResized`, `PrimaryWindow::inner_size`, and Stage 0 benchmarks. With `close_on_request: true` (default), `CloseRequested` broadcasts `WindowCloseRequested`, emits `AppExit::Success`, and exits `EventLoop` immediately. Multiple `WindowResized` or `CursorCaptureRequest` events in one frame apply only the final target state. *Alternative:* `LogicalSize`, delay close by one redraw, or apply events sequentially.
- **Crate-private `RunnerDriver` inside `window_runner.rs`:** Isolates pure event routing, input state mutation, focus gating, cursor capture, and tick orchestration from `EventLoop` so headless CI tests drive runner logic inside `App::run`. *Alternative:* rely solely on manual windowed testing.

## 4. Components

### `crates/eqx_window/src/window_runner.rs` (new)

Depends on `eqx_core`, `eqx_utils::input`, `crate::events`, `crate::winit_event_bridge`, `log`, and `winit`.

- `#[derive(Debug, Clone, PartialEq, Eq)] pub struct WindowConfig`: public fields `title: String`, `width: u32`, `height: u32`, `resizable: bool`, `close_on_request: bool`. `Default` sets `"Equivarx"`, `1280`, `720`, `true`, `true`. Chainable methods: `with_title(impl Into<String>)`, `with_size(u32, u32)`, `with_resizable(bool)`, `with_close_on_request(bool)`.
- `pub struct PrimaryWindow` (`impl Resource`): wraps `window: Arc<winit::window::Window>` and `focused: bool`. Public `winit`-free methods: `inner_size(&self) -> (u32, u32)`, `width(&self) -> u32`, `height(&self) -> u32`, `scale_factor(&self) -> f64`, `is_focused(&self) -> bool`. Crate-internal (`pub(crate)`): `new(Arc<winit::window::Window>)`, `winit_window(&self) -> &Arc<winit::window::Window>`, `set_focused(&mut self, bool)`.
- `pub struct WindowRunner`: constructed via `WindowRunner::new(config: WindowConfig)`, implements `eqx_core::runner::Runner`. Owns `WindowConfig`; inside `Runner::run`, exits early on `app.module_count() == 0` with `log::warn!` and `AppExit::Success`, otherwise creates `EventLoop::new()` and runs private `WinitAppHandler` implementing `winit::application::ApplicationHandler`.
- Private `RunnerDriver`: holds `is_focused: bool`, `close_on_request: bool`, `cursor_capture_cursor: EventCursor<CursorCaptureRequest>`, and `exit: Option<AppExit>`. Exposes crate-private methods for inserting `KeyboardState`, `MouseState`, and `CursorCaptureState` as `ReadOnly` resources, initializing modules, handling translated native input/window/focus/cursor-left/close events, running one redraw tick (`app.tick()`, latest-wins `CursorCaptureRequest` application via closure, `clear_transitions()` on `KeyboardState` and `MouseState`), and reconciling exit state.

### `crates/eqx_window/src/winit_event_bridge.rs` and `crates/eqx_window/src/lib.rs`

`winit_event_bridge.rs` removes all 8 temporary `#[cfg_attr(not(test), expect(dead_code, reason = "wired into WindowRunner in Stage 0 A4"))]` attributes now that `window_runner.rs` invokes every translator. `crates/eqx_window/src/lib.rs` declares `mod window_runner;`, exports `pub use window_display::WindowDisplay;` and `pub use window_runner::{PrimaryWindow, WindowConfig, WindowRunner};`, and updates `pub mod prelude` to export `PrimaryWindow`, `WindowConfig`, and `WindowDisplay`.

### `crates/eqx_window/src/window_display.rs`

Removes `EventLoop`, `ApplicationHandler`, `DisplayHandler`, private `keyboard: KeyboardState` on `State`, `winit_event_bridge` usage, and hardcoded `Escape`/close exit handling. `WindowDisplay` (`#[derive(Default)]`) owns `state: Option<State>` and `resize_cursor: EventCursor<WindowResized>`.

- `Module::init`: looks up `PrimaryWindow` in `AppContext`; if absent, logs `log::error!` and sends `AppExit::Error(NonZeroU8::MIN)` and returns. Otherwise clones `Arc<winit::window::Window>` via `primary.winit_window()` and builds `State` with `ctx.io().block_on(State::new(window))`. `State::new` guards initial `camera.aspect` as `1.0` when `config.width == 0 || config.height == 0`.
- `Module::update`: returns early if `self.state` is `None`. Collects `WindowResized` events via `self.resize_cursor` and, if non-empty, passes the last event's `(width, height)` to `state.resize(width, height)` (when `width == 0 || height == 0`, sets `config.width = 0` and `config.height = 0` without reconfiguring the swapchain; otherwise updates `config.width`, `config.height`, `camera.aspect = width as f32 / height as f32`, reconfigures surface, and rebuilds `depth_texture`). Reads `ctx.resource::<KeyboardState>()` to drive `state.update(keyboard)`. Calls `state.render()`, which returns `Ok(())` immediately if `config.width == 0 || config.height == 0`; on `Err(err)`, logs `log::error!` and sends `AppExit::Error(NonZeroU8::MIN)`.
- `Module::shutdown`: sets `self.state = None` to release GPU objects and its `Arc<winit::window::Window>` clone before `App::run` returns.

### `crates/eqx_prelude/src/init_config.rs` (new), `crates/eqx_prelude/src/lib.rs`, and `src/lib.rs`

`init_config.rs` defines exhaustive `pub enum AppMode { #[default] Headless, Windowed(WindowConfig) }` and `pub struct AppInitConfig { pub mode: AppMode, pub clock: FrameClock }` (`Default`: `Headless`, `WallClock`) with `headless()`, `windowed(WindowConfig)`, `with_clock(FrameClock)`, and `build(self) -> App` (creates `App::init()`, calls `with_clock(self.clock)`, and attaches `WindowRunner::new(cfg)` when `AppMode::Windowed(cfg)`).

`crates/eqx_prelude/src/lib.rs` replaces wholesale `pub use eqx_*` with curated `wgpu`/`winit`-free modules:

- `pub mod core`: submodules `app` (`App`), `context` (`AppContext`), `events` (`Event`, `EventCursor`), `exit` (`AppExit`), `module` (`Module`), `resources` (`Error`, `Resource`, `ResourcePermission`), `runner` (`Runner` only; omits `HeadlessRunner`), `runtime` (`IoRuntime`, `JoinError`, `TaskHandle`), and `time` (`FrameClock`, `FrameTime`).
- `pub mod utils`: submodule `input` (all 12 native input types from `eqx_utils::input`; omits `shader_src_from!` and `asset_file_path!`).
- `pub mod window`: submodule `events` (all 7 types from `eqx_window::events`) plus `PrimaryWindow`, `WindowConfig`, and `WindowDisplay` (omits `WindowRunner` and all `winit`/`wgpu` internals).
- `pub mod prelude`: `AppInitConfig`, `AppMode`, `eqx_core::prelude::*`, `eqx_utils::prelude::*`, and `eqx_window::prelude::*`.

`src/lib.rs` keeps `pub use eqx_prelude::prelude::*;` and `pub use eqx_prelude::{core, prelude, utils, window};`, updates facade unit tests for `AppInitConfig` and curated exports, and adds three `compile_fail,E0432` doctests in `src/lib.rs` doc comments verifying `use equivarx::window::WindowRunner;`, `use equivarx::core::runner::HeadlessRunner;`, and `use equivarx::utils::shader_src_from;` fail compilation from external crates.

### `examples/hello_cube/src/main.rs` and Docs

`examples/hello_cube/src/main.rs` constructs `App` via `AppInitConfig::windowed(WindowConfig::default().with_title("Hello Cube")).build()` and registers an example-local `EscapeExit` `Module` (`keyboard.just_pressed(KeyCode::Escape)` -> `ctx.send_event(AppExit::Success)`) alongside `WindowDisplay::default()`.

Update `docs/architecture.md` (ownership, Mermaid frame flow, and structural limits; flag the published Claude architecture artifact for republishing from Claude Code), `AGENTS.md`, `docs/roadmap/rendering/stage-0.md` (reflecting exhaustive `AppInitConfig` and checking off A4 on completion), and `docs/memory/core/runtime-and-event-loop-design.md` (A4 contracts and narrowed `#[non_exhaustive]` rule).

## 5. Data flow

1. **Startup assembly:** Caller constructs `AppInitConfig` and calls `.build()`, which initializes `eqx_core::app::App`, applies `FrameClock`, and installs `WindowRunner` for `AppMode::Windowed` (or leaves `HeadlessRunner` for `AppMode::Headless`). Caller registers modules via `App::add_module` and calls `App::run()`.
2. **Runner entry:** `App::run` runs `setup_modules()`, switches `AppContext` ownership to `ResourceOwner::Runner`, and invokes `WindowRunner::run(app)`. If `app.module_count() == 0`, `WindowRunner` logs a warning and returns `AppExit::Success` immediately.
3. **Window creation and init:** Inside `ApplicationHandler::resumed` (guarded to run once), `WindowRunner` creates the `Arc<winit::window::Window>` using `PhysicalSize::new(width, height)`, inserts `Runner`-owned `ReadOnly` resources `PrimaryWindow`, `KeyboardState`, `MouseState`, and `CursorCaptureState`, seeds `is_focused = window.has_focus()`, calls `app.init_modules()`, and checks `app.exit_status()`. If resource insertion fails or `app.exit_status()` is `Some`, it records `driver.exit` and calls `event_loop.exit()` without committing `self.window`; otherwise it commits `self.window = Some(window)` and calls `window.request_redraw()`.
4. **OS signal ingestion (between redraws):** Both `window_event` and `device_event` short-circuit immediately whenever `self.window.is_none()` or `self.driver.exit.is_some()` (preventing trailing queued `winit` events after `event_loop.exit()` from calling `app.tick()`), and `window_event` ignores events for other `WindowId`s. Supported events are translated via `winit_event_bridge`, broadcast via `ctx.send_event(...)`, and folded into `KeyboardState`, `MouseState`, or `PrimaryWindow`. `CursorLeft` calls `mouse.clear_position()`. `Focused(false)` clears `KeyboardState` and `MouseState` and disables `DeviceEvent::MouseMotion` forwarding until `Focused(true)`. `CloseRequested` sends `WindowCloseRequested`; if `close_on_request` is `true`, it also sends `AppExit::Success`, records `driver.exit = Some(AppExit::Success)`, and calls `event_loop.exit()`.
5. **Frame tick (on `RedrawRequested`):** `WindowRunner` calls `app.tick()` (which rotates event buffers, advances `FrameTime`, and runs each `Module::update` in registration order, including `WindowDisplay` reading `WindowResized` and `KeyboardState` to render). Immediately after `app.tick()`, `WindowRunner` collects `CursorCaptureRequest` events, applies the last request to the OS window (updating `CursorCaptureState.mode` only when `set_cursor_grab` succeeds, and updating `visible`), calls `clear_transitions()` on `KeyboardState` and `MouseState`, and either records `AppExit` and calls `event_loop.exit()` or calls `window.request_redraw()`.
6. **Teardown:** Before `WindowRunner::run` returns `AppExit`, it removes `PrimaryWindow` from `AppContext` and drops its `Arc<winit::window::Window>`. `App::run` then runs `shutdown_modules()` in reverse order (`WindowDisplay::shutdown` drops `State` and the final `Arc<winit::window::Window>` inside `wgpu::Surface<'static>`), destroying the OS window before `App::run` returns.

## 6. Error handling

### Zero registered modules in `WindowRunner`

If `app.module_count() == 0`, `WindowRunner::run` logs `log::warn!` and returns `AppExit::Success` without creating an event loop or blank window, matching `HeadlessRunner` and preventing an uncloseable window when `close_on_request` is `false`.

### OS event loop or window creation failure

If `EventLoop::new()`, `event_loop.create_window(...)`, or `event_loop.run_app(...)` returns `Err`, `WindowRunner` logs diagnostics via `log::error!` and returns `AppExit::Error(NonZeroU8::MIN)` (code `1`), reconciling with any prior `AppExit` using the first-`Error`-wins rule.

### Runner-owned resource collision on startup

If inserting any of `WindowRunner`'s four `Runner`-owned `ReadOnly` resources (`PrimaryWindow`, `KeyboardState`, `MouseState`, `CursorCaptureState`) fails with `resources::Error::AlreadyExists`, `WindowRunner` logs `log::error!`, exits the event loop, and returns `AppExit::Error(NonZeroU8::MIN)` (code `1`) instead of panicking or running with unwritable input resources. Ordinary module resource insertions remain unaffected and return `Result<(), resources::Error>` to their callers.

### `WindowDisplay` without `PrimaryWindow` or GPU surface failure

If `WindowDisplay::init` finds no `PrimaryWindow` resource (for example, registered under `AppMode::Headless`), it logs `log::error!`, sends `AppExit::Error(NonZeroU8::MIN)`, and leaves `state` as `None`. During `WindowDisplay::update`, `state == None` is a no-op, `0 x 0` surface size skips rendering cleanly, and `CurrentSurfaceTexture::Validation` logs `log::error!` and sends `AppExit::Error(NonZeroU8::MIN)`.

### OS cursor grab failure and repeated `resumed()`

If `window.set_cursor_grab(...)` returns `Err`, `WindowRunner` logs `log::warn!`, leaves `CursorCaptureState.mode` at its last known OS value, and still applies `window.set_cursor_visible(req.visible)` and updates `CursorCaptureState.visible`. Repeated `ApplicationHandler::resumed` callbacks after initial window creation are ignored without recreating the window or re-inserting resources.

## 7. Testing

### Coverage, form, and exact commands

Tests use Rust's built-in harness (`#[cfg(test)]` tests and doctests) in `crates/eqx_window/src/window_runner.rs`, `crates/eqx_window/src/winit_event_bridge.rs`, and `src/lib.rs`. Completion gates on:

- `cargo check --workspace`
- `cargo test --workspace`
- `cargo clippy -p eqx_core -p eqx_utils -p eqx_prelude -p equivarx --all-targets -- -D warnings`
- `cargo clippy -p eqx_window -p hello_cube --all-targets` (0 new warnings beyond pre-existing untouched `crates/eqx_window/src/{primitives,resource}.rs` and `examples/hello_cube/build.rs`)
- `cargo fmt -p eqx_core -p eqx_utils -p eqx_prelude -p equivarx -p hello_cube -- --check`, plus `rustfmt --edition 2021 --check crates/eqx_window/src/window_runner.rs crates/eqx_window/src/window_display.rs crates/eqx_window/src/winit_event_bridge.rs`, plus stdin check on `crates/eqx_window/src/lib.rs`
- `cargo doc --no-deps --workspace --document-private-items`, with `RUSTDOCFLAGS` set to `-D warnings`

Automated test cases:

- `crates/eqx_window/src/window_runner.rs`: headless `MockWindowRunner` implementing `Runner` inside real `App::run()` over a bounded finite scripted frame schedule (capped tick count, never an unbounded loop) to drive `RunnerDriver`: (a) two sibling modules ticking in registration order across 4 frames on `FrameClock::FixedStep(16ms)`, receiving keyboard, mouse button, cursor move, `CursorLeft`, focused vs. unfocused `MouseMotion`, wheel scroll, `WindowResized`, `WindowScaleFactorChanged`, and `WindowFocused(false)` (delivered before tick 4 so tick 3 runs with focus intact to isolate `clear_transitions()`), verifying `ResourceOwner::Runner` read-only enforcement (module `resource_mut::<KeyboardState>()` returns `Err(Error::ReadOnly)`), exact-once `EventCursor` delivery, and post-tick `clear_transitions()`; (b) `CloseRequested` with `close_on_request: true` (broadcasts `WindowCloseRequested`, exits immediately with `AppExit::Success`, runs `shutdown`) vs. `close_on_request: false` (broadcasts `WindowCloseRequested`, runs up to its bounded script until a module emits `AppExit::Success`); (c) `CursorCaptureRequest` latest-wins draining (two requests in one tick apply only the second) and OS grab failure keeping prior `CursorCaptureState.mode` while updating `visible`; (d) early `AppExit::Error(7)` in `Module::init` skips ticking and returns `AppExit::Error(7)`; (e) pre-inserted `Host`-owned `KeyboardState` triggers runner startup collision returning `AppExit::Error(1)`; (f) `WindowRunner` with zero modules returns `AppExit::Success` immediately; (g) `WindowDisplay` registered under `HeadlessRunner` returns `AppExit::Error(1)` without panicking.
- `crates/eqx_window/src/winit_event_bridge.rs`: existing translation unit tests stay green with all 8 temporary `dead_code` expectations removed.
- `src/lib.rs`: tests `AppInitConfig::headless().with_clock(FrameClock::FixedStep(Duration::from_millis(16))).build()` ticking a module 2 frames and returning `AppExit::Success`, `AppInitConfig::windowed(WindowConfig::default()).build().run()` returning `AppExit::Success` with zero modules, curated exports under `equivarx::{prelude, core, utils, window}`, and three `compile_fail` doctests asserting `equivarx::window::WindowRunner`, `equivarx::core::runner::HeadlessRunner`, and `equivarx::utils::shader_src_from` are unreachable from external crates.

### Predictions (will pass)

- In test (a), both sibling modules observe `frame_count` `1` through `4` and final `elapsed == 64ms`; unfocused `MouseMotion(10.0, -5.0)` produces `motion_delta() == (0.0, 0.0)`; focused `MouseMotion(4.0, -2.0)` produces `(4.0, -2.0)` during tick 2 and `(0.0, 0.0)` during tick 3 (still focused) after `clear_transitions()`, with held keys/buttons preserved and `just_pressed` cleared; `CursorLeft` sets `position() == None` while preserving a held mouse button; `Focused(false)` before tick 4 delivers `WindowFocused(false)` to both modules and clears held keys and buttons to empty on tick 4.
- In test (b), `close_on_request: true` stops before tick 1 with `AppExit::Success` and `shutdown_called == true`; `close_on_request: false` runs tick 1 where the module collects `WindowCloseRequested` and exits on tick 2 with `AppExit::Success`.
- In test (c), two requests `(Confined, true)` then `(Locked, false)` invoke the OS callback once with `(Locked, false)`; when the OS callback returns `Err`, `CursorCaptureState` holds `(CursorGrabMode::None, false)`.
- In tests (d), (e), and (g), `App::run()` returns `AppExit::Error(7)`, `AppExit::Error(1)`, and `AppExit::Error(1)` respectively with `ticks_run == 0`.
- All 3 `compile_fail` facade doctests fail compilation with unresolved-import errors (`E0432`).

### Falsifying configurations (can fail)

Each deliberate 1-line break is run once during implementation and reverted:

- Comment out `clear_transitions()` in `RunnerDriver::tick_frame` -> test (a) fails on tick 3 (`motion_delta` / `just_pressed` leaks across frames).
- Remove the `if !self.is_focused { return; }` guard on `MouseMotion` -> test (a) fails (`motion_delta` becomes `(10.0, -5.0)` while unfocused).
- Set `state.mode = req.mode` unconditionally on OS grab `Err` -> test (c) fails (`CursorCaptureState.mode` reports `Locked` despite failure).
- Ignore `self.close_on_request` and always exit on `CloseRequested` -> test (b) fails (`close_on_request: false` exits before module runs).
- Re-export `eqx_window::WindowRunner` in `crates/eqx_prelude/src/lib.rs` -> `compile_fail` doctest for `equivarx::window::WindowRunner` fails (compiles unexpectedly).

### Central-mechanism break (whole-suite coverage)

Replace `app.tick()` inside `RunnerDriver::tick_frame` with `None` and run `cargo test --workspace`: tests (a), (b) (`close_on_request: false`), and (c) in `crates/eqx_window/src/window_runner.rs` must fail. Separately, reverting `crates/eqx_prelude/src/lib.rs` to wholesale `pub use eqx_window as window;` must fail the `equivarx::window::WindowRunner` `compile_fail` doctest in `src/lib.rs`.

### Error and edge cases

- **Covered:** zero registered modules under `WindowRunner`, missing `PrimaryWindow` in `WindowDisplay`, runner-owned resource collision (`AlreadyExists`), early `AppExit::Error` during `init`, unfocused raw `MouseMotion`, `CursorLeft`, focus-loss input clear, `close_on_request` `true` vs. `false`, multiple `CursorCaptureRequest`s per frame, OS cursor-grab failure, `ReadOnly` permission enforcement on runner resources, and hidden internal exports on `equivarx`.
- **Deliberately not covered in automated tests:** live `EventLoop::new()` / `winit::window::Window` creation, Win32 modal drag/resize responsiveness, live `wgpu` surface creation/resizing/rendering (`State::new`, `State::resize`, `State::render` on a real GPU), repeated OS `resumed()` callbacks, and live OS `set_cursor_grab` calls. Headless CI has no display server or GPU surface; these are covered by the manual acceptance procedure below.

### Manual acceptance procedure (~1 minute)

Once implementation and automated checks are green, the owner verifies live windowed execution:

1. From the repository root with `OUT_DIR` set (until Stage 0 C3), run `cargo run -p hello_cube` and confirm a `1280 x 720` window titled `"Hello Cube"` opens and renders the textured cube.
2. Drag the window border to resize it (and drag the title bar) and confirm smooth rendering with undistorted aspect ratio; minimize the window to `0 x 0` and restore it to confirm zero crash or freeze.
3. Hold `W`, `A`, `S`, `D`, and arrow keys for continuous camera motion; while holding `W`, Alt-Tab away, release `W`, and Alt-Tab back to confirm the camera stops (no stuck key).
4. Press `Escape` and confirm the sibling `EscapeExit` module exits cleanly with process status 0.
5. Run `cargo run -p hello_cube` again and click the OS window close (`X`) button to confirm `close_on_request` exits cleanly with process status 0.

## 8. Non-goals

- **Decoupling GPU device/surface ownership and per-frame render descriptions from `WindowDisplay`:** Owned by Stage 0 **C1**.
- **Removing `OUT_DIR` and legacy `shader_src_from!` / `asset_file_path!` macros:** Owned by Stage 0 **C3**.
- **`egui` overlay pass and UI input-capture gating (`wants_keyboard_input`):** Owned by Stage 0 **D3**.
- **Scripted-input / replay fields on `AppInitConfig` and `fixed_update` scheduling:** Owned by **Engine Milestone 1** (`docs/roadmap/engine.md`).
- **Multi-window support or fullscreen/monitor/icon fields on `WindowConfig`:** Deferred until a real caller requires them (`docs/memory/arch/avoid-premature-abstraction.md`).
- **Fixing pre-existing warnings or formatting in untouched `crates/eqx_window/src/{primitives,resource}.rs` and `examples/hello_cube/build.rs`:** Unrelated to A4.
