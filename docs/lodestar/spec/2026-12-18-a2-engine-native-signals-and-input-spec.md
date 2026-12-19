# Stage 0 / A2: Engine-Native Signals and Input -- Design Spec

Date: 2026-12-18
Task: Stage 0, Task A2 (`docs/roadmap/rendering/stage-0.md`)
Status: Approved (2026-12-18)
Standalone document: None owed -- this spec and the resulting code and tests are the complete record.

## 1. Goal

Remove `winit` from `crates/eqx_utils` and define Equivarx's `winit`-free keyboard, mouse, and window event types (`Event`) alongside persistent input and cursor-capture state (`Resource`) across `eqx_utils::input` and `eqx_window::events`, isolating all `winit` translation inside `crates/eqx_window/src/winit_event_bridge.rs`. Separate raw event ingestion from host-controlled transition and delta clearing so persistent input state stays race-free across module registration order and supports Engine Milestone 1's deterministic per-tick input snapshots (`0..N` fixed steps per render frame).

## 2. Context

`crates/eqx_utils/Cargo.toml` currently depends on `eqx_core` and `winit = "0.30"`. `crates/eqx_utils/src/lib.rs` exports `pub mod input`, an empty `pub mod setup` (`crates/eqx_utils/src/setup.rs`, 0 bytes, which fails `cargo fmt -p eqx_utils -- --check`), and private `mod util_macros`. `crates/eqx_utils/src/input.rs` contains a 25-line `KeyState { Up, Pressed, Hold, Released }` enum and `Input` wrapping `HashMap<winit::keyboard::KeyCode, KeyState>`. Only two call sites touch it: `crates/eqx_window/src/camera.rs` imports `winit::keyboard::KeyCode` and checks `input.lookup(...) == KeyState::Pressed`, while `crates/eqx_window/src/window_display.rs` owns `input: Input` on `State`, writes `KeyState::Pressed` and `KeyState::Released` in `State::process_input`, and never advances transitions or clears held keys on focus loss. `crates/eqx_prelude/Cargo.toml` and `crates/eqx_prelude/src/lib.rs` re-export `eqx_core as core` and `eqx_window as window` without `eqx_utils`; `src/lib.rs` re-exports `eqx_prelude::prelude::*` and `eqx_prelude::{core, prelude, window}`.

Standing contracts bind this spec: `AGENTS.md`, `docs/memory/core/runtime-and-event-loop-design.md`, `docs/memory/arch/avoid-premature-abstraction.md`, `docs/roadmap/engine.md`, and `docs/roadmap/rendering/stage-0.md`. `eqx_core` enforces explicit `Event: Clone + Send + Sync + 'static` (`crates/eqx_core/src/events.rs`) and `Resource: Send + Sync + 'static` (`crates/eqx_core/src/resources.rs`) marker traits with no blanket implementations. Root `Cargo.toml` warns on unreasoned `#[allow]` and undocumented `unsafe`; CI (`.github/workflows/build.yml`) gates on `cargo check`, `cargo fmt`, `cargo clippy -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --document-private-items`. `eqx_window` currently carries 7 pre-existing untouched warnings in `primitives.rs`, `resource.rs`, and `window_display.rs`, plus pre-existing formatting drift in `crates/eqx_window/src/{primitives,resource}.rs`.

## 3. Architecture

All `winit` types stop at `crates/eqx_window/src/winit_event_bridge.rs` (except `crates/eqx_window/src/window_display.rs`'s temporary `EventLoop`, `Window`, `WindowEvent`, and `Escape`-exit match, which remain untouched until Stage 0 A4); `eqx_utils` depends solely on `eqx_core`, and both `eqx_utils::input` and `eqx_window::events` expose pure Rust types implementing `eqx_core`'s explicit `Event` and `Resource` markers.

Open design decisions, ordered most-expensive-to-reverse first:

- **Subsystem-owned event placement (`eqx_utils::input` vs. `eqx_window::events`):** Shared input events and persistent `KeyboardState` / `MouseState` live in `eqx_utils::input`; window lifecycle and cursor-capture types live in a `winit`-free submodule `eqx_window::events` (separate from `window_display.rs` because Stage 0 A4's `WindowRunner` produces them while `WindowDisplay` consumes them); module-specific events belong in their defining crates. Nothing below `eqx_window` (`eqx_core`, `eqx_utils`, `eqx_render`) consumes window events, avoiding an unnecessary cross-crate hop. *Alternative:* place window events in `eqx_utils::window`, adding a cross-crate dependency for window-only concepts.
- **Additive `#[non_exhaustive]` public boundary with exhaustive `ButtonState`:** Mark all extensible public enums (`KeyCode`, `MouseButton`, `MouseScrollUnit`, `CursorGrabMode`) and all public event/state structs (`KeyboardInput`, `MouseButtonInput`, `CursorMoved`, `MouseMotion`, `MouseWheel`, `ScrollDelta`, `WindowResized`, `WindowCloseRequested`, `WindowFocused`, `WindowScaleFactorChanged`, `CursorCaptureRequest`, `CursorCaptureState`) `#[non_exhaustive]` with `pub fn new(...)` constructors so external `occ` consumers stay source-compatible across additive fields and variants (`docs/roadmap/engine.md`). Keep `ButtonState { Pressed, Released }` exhaustive because physical button transitions are strictly binary. *Alternative:* leave event structs constructible via struct literals, which breaks `occ` whenever a field is added.
- **3-`HashSet` persistent state driven by host/runner (no `InputModule`):** `KeyboardState` and `MouseState` track `pressed`, `just_pressed`, and `just_released` as separate `HashSet`s with pure `handle_*` ingestion and `clear_transitions()` / `clear()` methods invoked by the host/runner around `app.tick()` (`WindowDisplay` in A2; `WindowRunner` in A4). This preserves same-frame press-plus-release taps, prevents module registration-order stale reads, and lets Engine Milestone 1 clear transitions only when a fixed simulation tick consumes the latched snapshot. *Alternative:* a 4-state `HashMap<KeyCode, KeyState>` enum (drops same-frame taps) or an `InputModule::update` (gives earlier-registered modules stale state).
- **Separate cursor vs. raw motion deltas and unit-preserving `ScrollDelta`:** `MouseState` tracks absolute window `position: Option<(f64, f64)>` and window-space `cursor_delta: (f64, f64)` from `CursorMoved` separately from raw sensor `motion_delta: (f64, f64)` from `MouseMotion`, paired with `CursorCaptureState` so visible-cursor code stays 1-to-1 with the OS pointer while locked-cursor FPS look reads unaccelerated `motion_delta` without double-counting. `ScrollDelta` preserves `lines: (f64, f64)` and `pixels: (f64, f64)` with no engine-owned `pixels_per_line` conversion because `winit` provides no authoritative scale. *Alternative:* merge both deltas behind a `cursor_locked` flag, or add `ScrollDelta::to_lines(pixels_per_line)`.

## 4. Components

### `crates/eqx_utils/Cargo.toml` and `crates/eqx_utils/src/lib.rs`

Remove `winit = "0.30"` from `crates/eqx_utils/Cargo.toml` so `eqx_core` is its sole dependency. Delete the empty `crates/eqx_utils/src/setup.rs` and remove `pub mod setup;` from `crates/eqx_utils/src/lib.rs`. Keep `mod util_macros;` untouched. Declare `pub mod input;` and `pub mod prelude;`, where `prelude` re-exports all 12 public types from `crate::input`: `ButtonState`, `CursorMoved`, `KeyCode`, `KeyboardInput`, `KeyboardState`, `MouseButton`, `MouseButtonInput`, `MouseMotion`, `MouseScrollUnit`, `MouseState`, `MouseWheel`, `ScrollDelta`.

### `crates/eqx_utils/src/input.rs`

Depends only on `std::collections::HashSet` and `eqx_core::{events::Event, resources::Resource}`. Defines physical key, mouse, and scroll types using `f64` for all cursor, motion, and scroll coordinates:

- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum KeyCode`: 82 physical key variants matching W3C / `winit` naming: `KeyA`..`KeyZ` (26), `Digit0`..`Digit9` (10), `F1`..`F12` (12), `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight` (4), `Space`, `Enter`, `Escape`, `Tab`, `Backspace`, `Delete`, `Insert` (7), `Home`, `End`, `PageUp`, `PageDown` (4), `ShiftLeft`, `ShiftRight`, `ControlLeft`, `ControlRight`, `AltLeft`, `AltRight`, `SuperLeft`, `SuperRight` (8), `Minus`, `Equal`, `BracketLeft`, `BracketRight`, `Backslash`, `Semicolon`, `Quote`, `Backquote`, `Comma`, `Period`, `Slash` (11).
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum ButtonState { Pressed, Released }` (exhaustive).
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct KeyboardInput { pub key: KeyCode, pub state: ButtonState, pub repeat: bool }` with `pub fn new(key: KeyCode, state: ButtonState, repeat: bool) -> Self` and `impl Event for KeyboardInput {}`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum MouseButton { Left, Right, Middle, Back, Forward, Other(u16) }`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct MouseButtonInput { pub button: MouseButton, pub state: ButtonState }` with `pub fn new(button: MouseButton, state: ButtonState) -> Self` and `impl Event for MouseButtonInput {}`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq)] pub struct CursorMoved { pub x: f64, pub y: f64 }` (window inner physical pixels from top-left) with `pub fn new(x: f64, y: f64) -> Self` and `impl Event for CursorMoved {}`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq)] pub struct MouseMotion { pub dx: f64, pub dy: f64 }` (raw relative sensor delta) with `pub fn new(dx: f64, dy: f64) -> Self` and `impl Event for MouseMotion {}`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum MouseScrollUnit { Line, Pixel }`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq)] pub struct MouseWheel { pub unit: MouseScrollUnit, pub x: f64, pub y: f64 }` with `pub fn new(unit: MouseScrollUnit, x: f64, y: f64) -> Self` and `impl Event for MouseWheel {}`.
- `#[non_exhaustive] #[derive(Debug, Default, Clone, Copy, PartialEq)] pub struct ScrollDelta { pub lines: (f64, f64), pub pixels: (f64, f64) }` with `pub fn new(lines: (f64, f64), pixels: (f64, f64)) -> Self` and `pub fn is_zero(&self) -> bool` (true when both tuples equal `(0.0, 0.0)`).
- `#[derive(Debug, Default, Clone)] pub struct KeyboardState` implementing `Resource`, owning private `pressed`, `just_pressed`, and `just_released: HashSet<KeyCode>`. Exposes `pub fn new() -> Self`, `pub fn is_pressed(&self, key: KeyCode) -> bool`, `pub fn just_pressed(&self, key: KeyCode) -> bool`, `pub fn just_released(&self, key: KeyCode) -> bool`, `pub fn handle_event(&mut self, event: KeyboardInput)`, `pub fn clear_transitions(&mut self)`, and `pub fn clear(&mut self)`.
- `#[derive(Debug, Default, Clone)] pub struct MouseState` implementing `Resource`, owning private `pressed`, `just_pressed`, and `just_released: HashSet<MouseButton>`, `position: Option<(f64, f64)>`, `cursor_delta: (f64, f64)`, `motion_delta: (f64, f64)`, and `scroll: ScrollDelta`. Exposes `pub fn new() -> Self`, `pub fn is_pressed(&self, button: MouseButton) -> bool`, `pub fn just_pressed(&self, button: MouseButton) -> bool`, `pub fn just_released(&self, button: MouseButton) -> bool`, `pub fn position(&self) -> Option<(f64, f64)>`, `pub fn cursor_delta(&self) -> (f64, f64)`, `pub fn motion_delta(&self) -> (f64, f64)`, `pub fn scroll(&self) -> ScrollDelta`, `pub fn handle_button_event(&mut self, event: MouseButtonInput)`, `pub fn handle_cursor_moved(&mut self, event: CursorMoved)`, `pub fn handle_motion(&mut self, event: MouseMotion)`, `pub fn handle_wheel(&mut self, event: MouseWheel)`, `pub fn clear_position(&mut self)`, `pub fn clear_transitions(&mut self)`, and `pub fn clear(&mut self)`.

### `crates/eqx_window/src/events.rs` and `crates/eqx_window/src/lib.rs`

`events.rs` is a `winit`-free submodule of `eqx_window` depending solely on `eqx_core::{events::Event, resources::Resource}`:

- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct WindowResized { pub width: u32, pub height: u32 }` (physical pixels) with `pub fn new(width: u32, height: u32) -> Self` and `impl Event`.
- `#[non_exhaustive] #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)] pub struct WindowCloseRequested;` with `pub fn new() -> Self` and `impl Event`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct WindowFocused { pub focused: bool }` with `pub fn new(focused: bool) -> Self` and `impl Event`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq)] pub struct WindowScaleFactorChanged { pub scale_factor: f64 }` with `pub fn new(scale_factor: f64) -> Self` and `impl Event`.
- `#[non_exhaustive] #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)] pub enum CursorGrabMode { #[default] None, Confined, Locked }`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct CursorCaptureRequest { pub mode: CursorGrabMode, pub visible: bool }` with `pub fn new(mode: CursorGrabMode, visible: bool) -> Self` and `impl Event`.
- `#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct CursorCaptureState { pub mode: CursorGrabMode, pub visible: bool }` with `pub fn new(mode: CursorGrabMode, visible: bool) -> Self`, manual `Default` returning `Self { mode: CursorGrabMode::None, visible: true }`, and `impl Resource`.

`crates/eqx_window/src/lib.rs` adds `pub mod events;` and `mod winit_event_bridge;`, and re-exports all 7 types from `crate::events` alongside `WindowDisplay` inside `pub mod prelude`.

### `crates/eqx_window/src/winit_event_bridge.rs`

Private module inside `eqx_window` isolating all `winit` 0.30 conversions into pure `pub(crate)` functions: `translate_key_code(winit::keyboard::KeyCode) -> Option<KeyCode>` (covering all 82 variants; unmapped variants return `None`), `translate_button_state(winit::event::ElementState) -> ButtonState`, `translate_key_event(&winit::event::KeyEvent) -> Option<KeyboardInput>` (returns `Some` for `PhysicalKey::Code(code)` when mapped, `None` for `PhysicalKey::Unidentified(_)` or unmapped codes), `translate_mouse_button(winit::event::MouseButton) -> MouseButton`, `translate_cursor_moved(winit::dpi::PhysicalPosition<f64>) -> CursorMoved`, `translate_mouse_motion((f64, f64)) -> MouseMotion`, `translate_scroll_delta(winit::event::MouseScrollDelta) -> MouseWheel` (`LineDelta(x, y)` widened via `f64::from`; `PixelDelta(pos)` copied as `f64`), `translate_window_resized(winit::dpi::PhysicalSize<u32>) -> WindowResized`, `translate_window_focused(bool) -> WindowFocused`, `translate_window_scale_factor(f64) -> WindowScaleFactorChanged`, and `translate_cursor_grab_mode(CursorGrabMode) -> winit::window::CursorGrabMode` (exhaustive match inside `eqx_window`). Translators not yet invoked by `window_display.rs` before Stage 0 A4 carry `#[cfg_attr(not(test), expect(dead_code, reason = "wired into WindowRunner in Stage 0 A4"))]` so both `cargo check`/`cargo clippy --lib` and `cargo test`/`cargo clippy --all-targets` emit zero new warnings (avoiding `unfulfilled_lint_expectations` when unit tests call them).

### `crates/eqx_window/src/camera.rs` and `crates/eqx_window/src/window_display.rs`

`camera.rs` removes `winit::keyboard::KeyCode` and `eqx_utils::input::{Input, KeyState}`, imports `eqx_utils::input::{KeyCode, KeyboardState}`, and changes `CameraController::update_camera(&self, camera: &mut Camera, keyboard: &KeyboardState)` to query `keyboard.is_pressed(KeyCode::...)`. `window_display.rs` makes zero rendering, `wgpu`, or event-loop changes, updating only four input-plumbing points: replace `input: Input` with `keyboard: KeyboardState` on `State`; in `State::process_input`, handle `WindowEvent::KeyboardInput { event, .. }` via `winit_event_bridge::translate_key_event(event)` -> `self.keyboard.handle_event(native)` and `WindowEvent::Focused(false)` via `self.keyboard.clear()`; pass `&self.keyboard` in `State::update`; and call `state.keyboard.clear_transitions()` at the end of `WindowEvent::RedrawRequested` after `state.update()` and `state.render()`.

### `crates/eqx_prelude`, `src/lib.rs`, and Docs

Add `eqx_utils = { path = "../eqx_utils", version = "0.1.0" }` to `crates/eqx_prelude/Cargo.toml`. In `crates/eqx_prelude/src/lib.rs`, add `pub use eqx_utils as utils;` and `pub use eqx_utils::prelude::*;` inside `pub mod prelude`. In `src/lib.rs`, export `pub use eqx_prelude::{core, prelude, utils, window};` and extend `facade_exports_prelude_and_qualified_modules` to verify `utils::input`, `window::events`, `prelude`, and `Event` / `Resource` bounds for the new types. Update `AGENTS.md` (root package re-exports and `eqx_utils` / `eqx_window` descriptions) and `docs/architecture.md` (Mermaid edge `eqx_prelude --> eqx_utils`, `eqx_prelude` / `eqx_utils` / `eqx_window` table rows, and note that the published Claude architecture artifact requires republishing from a Claude Code session).

## 5. Data flow

1. **OS event translation:** Between redraws, `winit` invokes `window_event` (and `device_event` in A4). `winit_event_bridge` translates supported events into native `eqx_utils::input` or `eqx_window::events` values, dropping unmapped physical keys.
2. **State ingestion:** In A2, `WindowDisplay` calls `keyboard.handle_event(event)` for translated keys and `keyboard.clear()` on `WindowEvent::Focused(false)`. In A4, `WindowRunner` broadcasts each native `Event` via `AppContext::send_event` and updates `Runner`-owned `ReadOnly` `KeyboardState` and `MouseState` resources (`handle_button_event`, `handle_cursor_moved`, `handle_motion`, `handle_wheel`, `clear_position` on `CursorLeft`, and `clear` on `Focused(false)`), forwarding `DeviceEvent::MouseMotion` only while focused.
3. **Transition rules:** On `KeyboardState::handle_event`: `ButtonState::Pressed` with `repeat: true` inserts into `pressed` without modifying `just_pressed`; `ButtonState::Pressed` with `repeat: false` inserts into `just_pressed` only when `pressed.insert(key)` returns `true`; `ButtonState::Released` inserts into `just_released` only when `pressed.remove(&key)` returns `true` and never removes `key` from `just_pressed`. `MouseState::handle_button_event` uses the same press/release rules without `repeat`. `MouseState::handle_cursor_moved` adds `(event.x - prev_x, event.y - prev_y)` to `cursor_delta` when `position` is `Some((prev_x, prev_y))` (leaving `cursor_delta` unchanged when `position` was `None`) and sets `position = Some((event.x, event.y))`. `handle_motion` adds `(event.dx, event.dy)` to `motion_delta`. `handle_wheel` adds `(event.x, event.y)` to `scroll.lines` for `MouseScrollUnit::Line` or `scroll.pixels` for `MouseScrollUnit::Pixel`.
4. **Read and clear:** During `update` (A2) or `app.tick()` (A4), consumers read `KeyboardState`, `MouseState`, and `CursorCaptureState` and collect broadcast `Event`s. After the frame or fixed-step tick consumes the state, the host calls `clear_transitions()`, clearing `just_pressed` / `just_released` and zeroing `cursor_delta`, `motion_delta`, and `scroll` while preserving `pressed` and `position`.
5. **Cursor capture command (A4 onward):** Modules emit `CursorCaptureRequest` via `AppContext::send_event`; after `app.tick()`, `WindowRunner` drains it, translates `CursorGrabMode` via `winit_event_bridge::translate_cursor_grab_mode`, applies grab mode and visibility to the window, and updates `CursorCaptureState`.

## 6. Error handling

### Unmapped or unidentified physical keys

`winit_event_bridge::translate_key_code` and `translate_key_event` return `None` for `PhysicalKey::Unidentified(_)` and any `winit::keyboard::KeyCode` outside the 82 mapped variants. Callers skip `None` without panicking or logging spam.

### Auto-repeat, duplicate presses, and stray releases

OS key auto-repeat (`repeat: true`) keeps the key in `pressed` without firing `just_pressed`. A duplicate `Pressed` for an already-held key or mouse button does not re-fire `just_pressed`. A `Released` for a key or button not currently in `pressed` is a no-op and does not fire `just_released`.

### Same-frame press-and-release taps

Receiving `Pressed` followed by `Released` for the same key or button before `clear_transitions()` leaves `is_pressed == false`, `just_pressed == true`, and `just_released == true` so quick taps are never dropped.

### Focus loss and cursor re-entry

`clear()` resets held keys/buttons, transitions, deltas, scroll, and sets `position = None` so Alt-Tabbing away never leaves stuck keys or stale coordinates. `clear_position()` sets `position = None` without releasing held buttons. On the next `CursorMoved` after `position == None`, `cursor_delta` remains `(0.0, 0.0)` so re-entering the window never spikes from `(0.0, 0.0)`.

### Zero-size resize and raw float inputs

`WindowResized` preserves OS-reported `(0, 0)` on minimize without panicking; GPU consumers such as `State::resize` continue guarding `width > 0 && height > 0`. Raw `f64` values from `winit` cursor, motion, scroll, and scale-factor events are forwarded without hidden clamping or panics.

## 7. Testing

### Coverage, form, and exact commands

Tests use Rust's built-in harness (`#[cfg(test)]` unit tests and doctests) in `crates/eqx_utils/src/input.rs`, `crates/eqx_window/src/events.rs`, `crates/eqx_window/src/winit_event_bridge.rs`, `crates/eqx_window/src/camera.rs`, and `src/lib.rs`, targeting observable contracts rather than `HashSet` basics. Completion gates on:

- `cargo check --workspace`
- `cargo test --workspace`
- `cargo clippy -p eqx_utils -p eqx_prelude -p equivarx --all-targets -- -D warnings`
- `cargo clippy -p eqx_window --all-targets` (0 new warnings beyond the 7 pre-existing untouched warnings in `primitives.rs`, `resource.rs`, and `window_display.rs`)
- `cargo fmt -p eqx_utils -p eqx_prelude -p equivarx -- --check`, plus `rustfmt --edition 2021 --check crates/eqx_window/src/events.rs crates/eqx_window/src/winit_event_bridge.rs crates/eqx_window/src/camera.rs crates/eqx_window/src/window_display.rs`, plus checking `crates/eqx_window/src/lib.rs` via stdin (`rustfmt --edition 2021 --check` piped from `crates/eqx_window/src/lib.rs` so `rustfmt` does not traverse untouched `primitives.rs`/`resource.rs`)
- `cargo doc --no-deps --workspace --document-private-items`, with `RUSTDOCFLAGS` set to `-D warnings`
- `cargo tree -p eqx_utils` (zero `winit` entries)

Unit and integration coverage:

- `crates/eqx_utils/src/input.rs`: (a) `KeyboardState` 4-frame press/hold/release lifecycle across `clear_transitions()`; (b) `repeat: true` while held and while unheld (never fires `just_pressed`, maintains `is_pressed`); (c) duplicate `Pressed` (`repeat: false`) suppression and stray `Released` suppression (kept together in one test that asserts an active press is unaffected by duplicates while an unheld key's release stays silent); (d) same-frame press+release tap preserving both `just_pressed` and `just_released`; (e) `clear()` asserting `is_pressed` and `just_pressed` are `true` before calling `clear()`, then asserting held keys and transitions are wiped; (f) `MouseState` button lifecycle (hold, duplicate-`Pressed` suppression, stray release, same-frame click), `position()` starting `None`, first `CursorMoved` leaving `cursor_delta == (0.0, 0.0)`, multi-move `cursor_delta` accumulation, `MouseMotion` accumulation independent of `CursorMoved` (no double-count), `MouseWheel` `Line` vs. `Pixel` accumulation into `ScrollDelta` and `is_zero()`, `clear_position()` preserving held buttons and preventing a jump on the next `CursorMoved`, `clear_transitions()` zeroing deltas/scroll/transitions while preserving `pressed` and `position`, and `clear()` resetting all fields; (g) `AppContext` test inserting `KeyboardState` and `MouseState` as `ReadOnly` `Resource`s and broadcasting/collecting all 5 input `Event` types; (h) two `compile_fail,E0277` doctests placed on `pub struct KeyboardState` and `pub struct KeyboardInput` verifying `KeyboardState` cannot be passed to `send_event` and `KeyboardInput` cannot be passed to `insert_resource`.
- `crates/eqx_window/src/events.rs`: `AppContext` test broadcasting/collecting all 5 window `Event` types (`WindowResized` including `0 x 0`, `WindowCloseRequested`, `WindowFocused`, `WindowScaleFactorChanged`, `CursorCaptureRequest`) and inserting `CursorCaptureState::default()` (`mode == CursorGrabMode::None`, `visible == true`) as a `ReadOnly` `Resource`.
- `crates/eqx_window/src/winit_event_bridge.rs`: compact table test covering all 82 `translate_key_code` mappings plus unmapped keys (`winit::keyboard::KeyCode::F35` and `MediaPlayPause` -> `None`); `translate_button_state`; `translate_mouse_button` across all 6 variants including `Other(7)`; `translate_cursor_moved`, `translate_mouse_motion`, `translate_scroll_delta` (`LineDelta` and `PixelDelta`), `translate_window_resized` (including `0 x 0`), `translate_window_focused`, `translate_window_scale_factor`, and all 3 `translate_cursor_grab_mode` variants.
- `crates/eqx_window/src/camera.rs`: `CameraController::update_camera` with `KeyCode::KeyW` pressed and held across two frames (`clear_transitions()` between them) advances `camera.pos` toward `camera.target` on both frames.
- `src/lib.rs`: extends `facade_exports_prelude_and_qualified_modules` to assert `equivarx::utils::input::*`, `equivarx::window::events::*`, and `equivarx::prelude::*` exports, `Event` / `Resource` bounds, and external-crate construction of every `#[non_exhaustive]` event and state struct via `::new()` (including `WindowCloseRequested::new()`).

### Predictions (will pass)

- `cargo tree -p eqx_utils` reports 0 occurrences of `winit` (only `eqx_utils -> eqx_core -> {env_logger, log, tokio}`).
- Feeding `CursorMoved(120.0, 80.0)`, `CursorMoved(135.0, 70.0)`, and `CursorMoved(130.0, 75.0)` alongside `MouseMotion(4.5, -2.0)` and `MouseMotion(-1.5, 3.0)` in one frame yields `position() == Some((130.0, 75.0))`, `cursor_delta() == (10.0, -5.0)`, and `motion_delta() == (3.0, 1.0)`; after `clear_transitions()`, `position()` stays `Some((130.0, 75.0))` while both deltas equal `(0.0, 0.0)`.
- Feeding `MouseWheel(Line, 0.0, 1.0)` and `MouseWheel(Pixel, 2.5, -12.0)` yields `scroll().lines == (0.0, 1.0)`, `scroll().pixels == (2.5, -12.0)`, and `!scroll().is_zero()`; after `clear_transitions()`, `scroll().is_zero()` is `true`.
- Holding `KeyCode::KeyW` with `CameraController::new(0.2)` from `pos = (0.0, 0.0, 5.0)` to `target = (0.0, 0.0, 0.0)` moves `camera.pos.z` from `5.0` to `4.8` on frame 1 and (after `clear_transitions()`) from `4.8` to `4.6` on frame 2 within `1e-5`.
- Both `compile_fail,E0277` doctests fail compilation with `E0277`.

### Falsifying configurations (can fail)

Each deliberate 1-line break is run once during implementation to confirm its target test goes red, then reverted:

- Remove the `if event.repeat` guard in `KeyboardState::handle_event` -> auto-repeat unit test fails (`just_pressed` becomes `true`).
- Add `self.just_pressed.remove(&event.key);` inside the `Released` branch of `KeyboardState::handle_event` -> same-frame tap test fails (`just_pressed` becomes `false`).
- Default `prev` to `(0.0, 0.0)` instead of `self.position` in `MouseState::handle_cursor_moved` -> cursor delta test fails (`cursor_delta` becomes `(130.0, 75.0)` instead of `(10.0, -5.0)`).
- Change `keyboard.is_pressed(KeyCode::KeyW)` to `keyboard.just_pressed(KeyCode::KeyW)` in `CameraController::update_camera` -> camera multi-frame hold test fails on frame 2 (`camera.pos.z` stays `4.8`).
- Change `translate_key_code`'s wildcard arm from `None` to `Some(KeyCode::Escape)` -> unmapped-key translation test fails on `KeyCode::F35`.

### Central-mechanism break (whole-suite coverage)

Make `KeyboardState::handle_event` a no-op and run `cargo test --workspace`: all `KeyboardState` tests asserting press, hold, or release state in `crates/eqx_utils/src/input.rs` (including (a)-(e)) AND `CameraController`'s multi-frame hold test in `crates/eqx_window/src/camera.rs` must fail. Separately, re-adding `winit = "0.30"` to `crates/eqx_utils/Cargo.toml` fails the `cargo tree -p eqx_utils` zero-`winit` gate.

### Error and edge cases

- **Covered:** OS auto-repeat (`repeat: true` while held and unheld), duplicate `Pressed`, stray `Released`, same-frame press+release tap, focus-loss `clear()`, `clear_position()` preserving held buttons and preventing re-entry delta jumps, `CursorMoved` vs. `MouseMotion` independence, `Line` vs. `Pixel` scroll separation, unmapped physical keys, `MouseButton::Other(u16)`, `WindowResized` `0 x 0`, and `Event`/`Resource` compile-time separation.
- **Deliberately not covered:** End-to-end `winit::event::WindowEvent` dispatch including `ScaleFactorChanged` (`winit`'s `InnerSizeWriter` is opaque and unconstructible in unit tests; exercised manually and wired into `WindowRunner` in Stage 0 A4), `winit::event::KeyEvent` construction inside unit tests (its `platform_specific` field is `pub(crate)` in `winit` 0.30, so unit tests cover `translate_key_code` and `translate_button_state` directly while manual verification exercises `translate_key_event` live), and `NaN`/`Inf` cursor/scroll floats (passed through raw).

### Manual acceptance procedure (~30 seconds)

Because headless tests cannot open a live OS window, the owner verifies live input behavior once implementation completes:

1. From the repository root with `OUT_DIR` set (as required until Stage 0 C3), run `cargo run -p hello_cube` and confirm the textured cube window opens and renders normally.
2. Hold `W`, `A`, `S`, `D`, and arrow keys across multiple frames and confirm smooth continuous camera movement.
3. While holding `W`, Alt-Tab to another window, release `W`, and Alt-Tab back to confirm the camera is stationary (no stuck key after focus loss).
4. Press `Escape` or click the window close button and confirm clean process exit with status 0.

## 8. Non-goals

- **`WindowRunner`, non-blocking `WindowDisplay`, `AppInitConfig`, and curated `eqx_prelude` facade submodules:** Owned by Stage 0 **A4** (`docs/roadmap/rendering/stage-0.md`).
- **Applying `CursorCaptureRequest` to the OS window or mutating `CursorCaptureState` at runtime:** Owned by Stage 0 **A4** (`WindowRunner`).
- **Replacing `crates/eqx_utils/src/util_macros.rs` shader/asset path macros:** Owned by Stage 0 **C3**.
- **`egui` input capture / `wants_keyboard_input` resource:** Owned by Stage 0 **D3**.
- **`fixed_update` accumulator and per-tick input snapshot scheduling:** Owned by **Engine Milestone 1** (`docs/roadmap/engine.md`); A2 supplies the `Clone` state and separated `clear_transitions()` seam it requires.
- **Module dependency declaration and checking on `App`/`Module`:** Deferred to a future `eqx_core` task once multiple interdependent modules exist.
- **Cleaning up the 7 pre-existing warnings in `crates/eqx_window/src/{primitives,resource,window_display}.rs` or pre-existing formatting drift in `crates/eqx_window/src/{primitives,resource}.rs`:** Unrelated to A2 and left untouched.
