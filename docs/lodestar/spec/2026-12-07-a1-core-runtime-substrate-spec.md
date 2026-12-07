# Stage 0 / A1: Core Runtime Substrate -- Design Spec

Date: 2026-12-07
Task: Stage 0, Task A1 (`docs/roadmap/rendering/stage-0.md`)
Status: Approved (2026-12-07)

## 1. Goal

Rename `crates/eqx_app` to `crates/eqx_core` and turn it into Equivarx's `winit`-free, `wgpu`-free runtime substrate: ordered module lifecycle (`setup`, `init`, `update`, `shutdown`), access-controlled typed singleton resources, exact-once double-buffered broadcast events, a configurable frame clock (`WallClock` and `FixedStep`), uniform exit signaling via `AppExit`, and a pluggable `Runner` host that defaults to headless execution. This establishes the frame-loop and cross-module communication boundary that Stage 0 tasks A2 (native signals), A4 (`WindowRunner` and non-blocking `WindowDisplay`), and D1 (headless bench) build on.

## 2. Context

The workspace currently puts the application shell in `crates/eqx_app` (`Cargo.toml`, `src/lib.rs`, `src/app.rs`, `src/module.rs`, `src/runtime.rs`), re-exported through `crates/eqx_prelude/src/lib.rs` and `src/lib.rs`, and depended on by `crates/eqx_utils/Cargo.toml` and `crates/eqx_window/Cargo.toml`. Today `App::init()` initializes `env_logger` via `.init()` (panicking if called twice in one process) and starts `IoRuntime` (`crates/eqx_app/src/runtime.rs`). `App::load_modules` calls `Module::setup(&mut self)` eagerly on registration, and `App::run` calls `Module::init(&mut self, &IoRuntime)` once in a loop and never calls `Module::update`. `WindowDisplay` in `crates/eqx_window/src/window_display.rs` runs `winit`'s blocking `EventLoop::run_app` directly inside `Module::init`. `examples/hello_cube/src/main.rs` calls `App::init().load_modules(vec![Box::new(WindowDisplay::default())]).run()`.

Settled cross-session architecture decisions in `docs/memory/core/runtime-and-event-loop-design.md` bind this spec: Option B pluggable `Runner`, stateful `Module` receiving `&mut AppContext`, strict prohibition on `get_module(id)` or direct module-to-module references, two-frame double-buffered `Events` with per-consumer `EventCursor<E>`, and keeping `eqx_core` free of `winit` and `wgpu`. Workspace lints in `Cargo.toml` deny unreasoned `#[allow]` and undocumented `unsafe`, and CI (`.github/workflows/build.yml`) gates on `cargo check`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --document-private-items`.

## 3. Architecture

`App` owns the registered modules, `AppContext`, `ClockDriver`, and an optional `Box<dyn Runner>` as sibling fields so Rust statically splits mutable borrows between `self.modules` and `&mut self.context` with no interior mutability (`RefCell` / `Mutex`) and structurally prevents modules from accessing other modules. `AppContext` keeps resource and event storage private, exposing narrow ownership- and access-checked methods alongside read-only `io()` and `time()` handles. Modules never use deferred command queues; Rust's non-lexical lifetimes end an event-read borrow as soon as the loop finishes, allowing immediate resource mutation afterward.

Open design decisions, ordered most-expensive-to-reverse first:

- **Explicit `Resource` and `Event` marker traits (`Send + Sync + 'static`, no blanket impls):** Enforces at compile time that events cannot be inserted as resources and resources cannot be sent as events, prepares both containers for future inter-module parallelism, and prevents bare-primitive key collisions. *Alternative:* plain `Send + Sync + 'static` bounds, which avoid one-line trait impls at the cost of allowing category mix-ups and bare key collisions.
- **Encapsulated `AppContext` with 3-tier `ResourceAccess` (`ReadOnly`, `ReadWrite`, `Public`) and pure broadcast `Events`:** Dropping a `Private` tier keeps module-local state as plain Rust struct fields and makes `ctx.resource::<R>()` infallible (`Option<&R>`). Keeping `Events` read-only broadcast avoids registration-order-sensitive event consumption; UI capture belongs in a `ReadOnly` resource later (D3). *Alternative:* public `Resources`/`Events` fields or a 4th `Private` tier with fallible reads.
- **`App::run(&mut self) -> AppExit` and `Runner::run(self: Box<Self>, app: &mut App) -> AppExit`:** Preserves `examples/hello_cube/src/main.rs`, lets tests inspect resources after `run()`, and fits `winit` 0.30's `&mut ApplicationHandler` in A4. *Alternative:* consuming `self` by value, which drops post-run inspection.
- **`Events::advance()` at the start of `App::tick()` and per-yielded-item `EventCursor` advance:** Runner-injected events live for one tick; intra-tick module events survive into the next tick for earlier-registered modules; breaking early out of an event loop leaves unvisited events readable within the two-frame window. *Alternative:* end-of-tick swap and eager cursor advance.
- **Deferred `setup()` at `App::run()` and reverse-order `shutdown()`:** Keeps builder calls (`insert_resource`, `add_module`) order-independent while running `setup` -> `init` -> `update` in registration order and `shutdown` in reverse order. *Alternative:* eager `setup()` on registration and `Drop`-only teardown.

## 4. Components

### `crates/eqx_core/Cargo.toml` and `crates/eqx_core/src/lib.rs`

Replaces `crates/eqx_app`. Keeps `edition = "2021"`, `[lints] workspace = true`, and dependencies `env_logger = "0.11"`, `log = "0.4"`, and `tokio = { version = "1.47", features = ["rt-multi-thread"] }`. Declares private submodules (`app`, `context`, `events`, `exit`, `module`, `resources`, `runner`, `runtime`, `time`) and re-exports the public API through `pub mod prelude`: `App`, `AppContext`, `AppExit`, `Event`, `EventCursor`, `FrameClock`, `FrameTime`, `HeadlessRunner`, `IoRuntime`, `Module`, `ModuleId`, `Resource`, `ResourceAccess`, `ResourceAccessError`, `Runner`, `TaskHandle`, `TaskJoinError`.

### `crates/eqx_core/src/module.rs` -- `ModuleId` and `Module`

`#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct ModuleId(u64)` with `pub(crate) fn new(raw: u64) -> Self`, `pub fn as_u64(self) -> u64`, and `Display`. `pub trait Module` (no `Send` bound, allowing main-thread-only module internals such as `WindowDisplay`) defines five defaulted methods: `fn name(&self) -> &'static str { std::any::type_name::<Self>() }`, `fn setup(&mut self, _ctx: &mut AppContext) {}`, `fn init(&mut self, _ctx: &mut AppContext) {}`, `fn update(&mut self, _ctx: &mut AppContext) {}`, and `fn shutdown(&mut self, _ctx: &mut AppContext) {}`. Depends only on `AppContext`.

### `crates/eqx_core/src/resources.rs` -- `Resource`, `ResourceAccess`, `ResourceAccessError`, internal `Resources`

Public types: `pub trait Resource: Send + Sync + 'static {}` (no blanket impl); `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ResourceAccess { ReadOnly, ReadWrite, Public }`; `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ResourceAccessError { AlreadyExists, ReadOnly, NotPublic }` implementing `Display` and `std::error::Error`. Internal `pub(crate) enum ResourceOwner { Host, Module(ModuleId) }` and `pub(crate) struct Resources` storing `HashMap<TypeId, ResourceEntry>` where `ResourceEntry { owner: ResourceOwner, access: ResourceAccess, value: Box<dyn Any + Send + Sync> }`. Enforces: `insert_resource` is insert-only and returns `Err(ResourceAccessError::AlreadyExists)` if `R` already exists (leaving the existing entry untouched); any caller may read (`&R`) or check existence; updating an existing resource goes through `resource_mut` (preserving original `owner` and `access`), allowed for `owner`, `ReadWrite`, and `Public`, and rejected for non-owner `ReadOnly` with `Err(ResourceAccessError::ReadOnly)`; `remove_resource` is allowed for `owner` or `Public`, and rejected for non-owner `ReadOnly` or `ReadWrite` with `Err(ResourceAccessError::NotPublic)`.

### `crates/eqx_core/src/events.rs` -- `Event`, `EventCursor<E>`, internal `Events`

Public types: `pub trait Event: Send + Sync + 'static {}` (no blanket impl) and `pub struct EventCursor<E: Event>` (`pub fn new() -> Self`, intentionally not `Copy`, with manual `Debug` and `Default` impls rather than `#[derive]` so `E` is not required to implement `Debug` or `Default`) holding `next_seq: u64` and `PhantomData<fn() -> E>`. Internal `pub(crate) struct Events` stores `HashMap<TypeId, Box<dyn ErasedEventChannel>>`, where private `EventChannel<E>` holds `previous: Vec<EventEntry<E>>`, `current: Vec<EventEntry<E>>`, and monotonic `next_seq: u64`, and private `trait ErasedEventChannel: Send + Sync` adds `fn advance(&mut self)` plus `Any` downcasting so `Events::advance()` clears `previous` and swaps `previous`/`current` across all channels in place without per-event heap boxing or cross-type scanning. `Events::read` computes O(1) unread slices in `previous` then `current` and yields `&E` via an internal `EventIter<'a, E>` returned as `impl Iterator<Item = &'a E>` on `AppContext`, updating `cursor.next_seq = entry.seq + 1` on each yielded item. Reading an unsent event type yields an empty iterator. **Implementation review note:** `crates/eqx_core/src/events.rs` requires specific inspection during code review to confirm the private `EventChannel<E>` / `ErasedEventChannel` internals stay minimal, free of unnecessary abstraction, and exact on cursor/lag/expiry edge cases.

### `crates/eqx_core/src/time.rs` -- `FrameClock`, `FrameTime`, internal `ClockDriver`

`#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub enum FrameClock { #[default] WallClock, FixedStep(Duration) }`. `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct FrameTime` exposes `frame_count() -> u64` (`0` during `setup`/`init`, `1` on the first tick), `delta() -> Duration`, `delta_secs() -> f32`, `delta_secs_f64() -> f64`, `elapsed() -> Duration`, `elapsed_secs() -> f32`, and `elapsed_secs_f64() -> f64`. Internal `pub(crate) struct ClockDriver` stores `FrameClock` and `last_tick: Option<Instant>`, anchors `last_tick = Some(Instant::now())` at `init_modules()` so initialization time does not inflate frame 1, and advances `FrameTime` on each tick using `saturating_duration_since` (`WallClock`) or the fixed `Duration` (`FixedStep`), maintaining `elapsed == sum of deltas`.

### `crates/eqx_core/src/exit.rs` -- `AppExit`

`#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum AppExit { Success, Error(NonZeroU8) }` implementing `Event`. No redundant helper methods; callers pattern-match the enum directly.

### `crates/eqx_core/src/context.rs` and `crates/eqx_core/src/runtime.rs` -- `AppContext` and `IoRuntime`

`runtime.rs` moves unchanged from `crates/eqx_app/src/runtime.rs` (`IoRuntime`, `TaskHandle`, `TaskJoinError`). `AppContext` owns private `io: IoRuntime`, `time: FrameTime`, `resources: Resources`, `events: Events`, and `active_owner: ResourceOwner` (default `Host`). Public methods: `io(&self) -> &IoRuntime`, `time(&self) -> FrameTime`, `insert_resource<R: Resource>(&mut self, resource: R, access: ResourceAccess) -> Result<(), ResourceAccessError>`, `remove_resource<R: Resource>(&mut self) -> Result<Option<R>, ResourceAccessError>`, `resource<R: Resource>(&self) -> Option<&R>`, `resource_mut<R: Resource>(&mut self) -> Result<Option<&mut R>, ResourceAccessError>`, `has_resource<R: Resource>(&self) -> bool`, `send_event<E: Event>(&mut self, event: E)`, and `read_events<'a, E: Event>(&'a self, cursor: &'a mut EventCursor<E>) -> impl Iterator<Item = &'a E>`. Internal helpers allow `App` to swap `active_owner` (via a small RAII guard so unwinds restore `Host`), advance `events`, and update `time`.

### `crates/eqx_core/src/runner.rs` and `crates/eqx_core/src/app.rs` -- `Runner`, `HeadlessRunner`, `App`

`pub trait Runner { fn run(self: Box<Self>, app: &mut App) -> AppExit; }`. `pub struct HeadlessRunner;` returns `AppExit::Success` immediately when `app.module_count() == 0`; otherwise calls `app.init_modules()`, loops checking `app.exit_status()` and `app.tick()` until `Some(exit)`, and returns `exit` (`App::run()` owns calling private `setup_modules()` before and `shutdown_modules()` after `runner.run(self)`).

`App` owns `modules: Vec<RegisteredModule>` (`id: ModuleId`, `module: Box<dyn Module>`), `next_module_id: u64`, `context: AppContext`, `clock: ClockDriver`, `runner: Option<Box<dyn Runner>>`, `exit_cursor: EventCursor<AppExit>`, `exit: Option<AppExit>`, and `phase: LifecyclePhase` (`Unstarted | SetUp | Running | ShutDown`). Builder methods (valid only in `Unstarted`): `init() -> Self` (uses `env_logger::builder().filter(None, LevelFilter::Info).try_init()`), `add_module(&mut self, module: impl Module + 'static) -> &mut Self`, `load_modules(&mut self, modules: Vec<Box<dyn Module>>) -> &mut Self`, `insert_resource<R: Resource>(&mut self, resource: R, access: ResourceAccess) -> &mut Self` (inserts as `Host`; panics if `R` is already present), `with_clock(&mut self, clock: FrameClock) -> &mut Self`, and `with_runner(&mut self, runner: impl Runner + 'static) -> &mut Self`. Inspection and runner-facing methods: `runtime(&self) -> &IoRuntime` (valid in any phase), `module_count(&self) -> usize`, `context(&self) -> &AppContext`, `context_mut(&mut self) -> &mut AppContext`, `init_modules(&mut self)`, `tick(&mut self) -> Option<AppExit>`, `exit_status(&mut self) -> Option<AppExit>`. Private lifecycle helpers: `setup_modules(&mut self)` and `shutdown_modules(&mut self)`. Entry point: `run(&mut self) -> AppExit`.

### Workspace rename, A1 bridge, and docs

Update `crates/eqx_prelude/Cargo.toml`, `crates/eqx_prelude/src/lib.rs`, `crates/eqx_utils/Cargo.toml`, and `crates/eqx_window/Cargo.toml` from `eqx_app` to `eqx_core`, and delete `crates/eqx_app`. In `crates/eqx_window/src/window_display.rs`, update `impl Module for WindowDisplay` to `fn init(&mut self, ctx: &mut AppContext)`, pass `ctx.io()` to `DisplayHandler`, and send `ctx.send_event(AppExit::Success)` after `event_loop.run_app(&mut handler).unwrap()` returns (removing the empty `setup`/`update` overrides). `examples/hello_cube/src/main.rs` remains unchanged. Update `AGENTS.md` and `docs/architecture.md` (flagging the published Claude architecture artifact for republishing from a Claude Code session).

## 5. Data flow

1. **Build (`Unstarted`):** Caller builds `App::init()`, inserting host resources, configuring `FrameClock` / `Runner`, and registering modules in any order. Each module gets a monotonic `ModuleId(u64)`; no hooks run yet.
2. **Setup (`Unstarted -> SetUp`):** `App::run()` calls private `setup_modules()`, executing each module's `setup(&mut ctx)` in registration order with `active_owner = Module(id)` and polling `exit_cursor` after each module. If any module emits `AppExit` during `setup()`, `App::run()` stops immediately (skipping remaining modules' `setup()`, `Runner::run()`, and all `init()` / `shutdown()` hooks), transitions `phase` to `ShutDown`, and returns that `AppExit`. Otherwise `App::run()` takes `runner` (default `HeadlessRunner`) and invokes `runner.run(self)`.
3. **Init (`SetUp -> Running`):** `Runner` publishes any host resources via `app.context_mut()` (`active_owner = Host`) and calls `app.init_modules()`, which executes each module's `init(&mut ctx)` in registration order, anchors `ClockDriver`, polls `exit_cursor`, and transitions `SetUp -> Running`.
4. **Tick (`Running`):** On each `app.tick()`: (a) poll `exit_cursor` and return `Some(exit)` immediately if exit was already requested (in `init`, or by the `Runner` before `tick()`); (b) call `context.events.advance()` to drop two-frame-old `previous` events and swap `current` into `previous`; (c) advance `context.time` via `clock`; (d) run each module's `update(&mut ctx)` in registration order with its `active_owner`; (e) poll `exit_cursor` and return `self.exit`.
5. **Shutdown (`Running | SetUp -> ShutDown`):** On return from `runner.run(self)`, `App::run()` calls private `shutdown_modules()`, which runs `shutdown(&mut ctx)` in reverse registration order with each module's `active_owner` if `phase == Running`, and unconditionally transitions `phase` to `ShutDown` (including when 0 modules exited early or a custom runner returned before `init_modules()`). Returns `AppExit`.

## 6. Error handling

### Resource access violations

Returning `Err(ResourceAccessError::AlreadyExists)` (calling `insert_resource` when type `R` already exists), `Err(ResourceAccessError::ReadOnly)` (non-owner calling `resource_mut` on a `ReadOnly` resource), or `Err(ResourceAccessError::NotPublic)` (non-owner calling `remove_resource` on a `ReadOnly` or `ReadWrite` resource) leaves the existing entry unchanged and surfaces the error to the calling module. Calling `App::insert_resource` on the builder with a duplicate resource type panics.

### Simultaneous exit events

When multiple `AppExit` events arrive in the same tick, `App::poll_exit()` gives `AppExit::Error` precedence over `AppExit::Success` and preserves the first `Error` code, preventing a simultaneous normal exit from masking a failure status.

### Invalid lifecycle calls

Calling builder methods (`add_module`, `load_modules`, `insert_resource`, `with_clock`, `with_runner`) or `run()` when `phase != Unstarted`, or calling `tick()` when `phase != Running`, panics with a message naming the invalid phase transition. Calling public `init_modules()` when already `Running` logs `log::warn!` and no-ops; calling `init_modules()` when `ShutDown` or `Unstarted` logs `log::error!` and no-ops. Private `setup_modules()` and `shutdown_modules()` are invoked solely by `App::run()` in their valid phases. `runtime(&self)` is valid in every phase.

### Repeated logger initialization and internal downcasts

`App::init()` uses `env_logger::Builder::try_init()` and ignores `SetLoggerError` so multiple `App` instances in one test process do not panic. Internal `TypeId`-keyed downcasts in `resources.rs` and `events.rs` rely on insertion invariants and panic with a descriptive `.expect(...)` message if ever violated.

## 7. Testing

### Coverage, form, and exact commands

Tests live in Rust's built-in harness: unit tests in `crates/eqx_core/src/{resources,events,time,runtime}.rs`, behavioral integration tests in `crates/eqx_core/tests/app_lifecycle.rs`, and `compile_fail` doctests on `AppContext::insert_resource` and `AppContext::send_event`. Every test targets an observable behavioral contract rather than standard-library `HashMap` basics or private layout. Completion gates on all five commands exiting 0 with zero warnings:

- `cargo check --workspace`
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --document-private-items`
- `cargo test --workspace`

Unit tests cover: (a) the 3-tier `ResourceAccess` permission matrix across `Host` and two distinct `ModuleId`s (insert-only `AlreadyExists`, read, mutate `ReadOnly`, remove `NotPublic`, verifying denied operations leave state intact and owner/access are preserved across `resource_mut`); (b) `Events` exact-once multi-cursor delivery, two-frame expiry, partial iterator consumption (`break` leaves unvisited events readable), lagging cursor recovery across dropped frames, and unsent-type empty reads; (c) `FrameTime` exact `FixedStep` arithmetic and monotonic `WallClock` progression; (d) existing `IoRuntime` async/blocking task test; and (e) compile-time `Send + Sync` assertion on `Resources` and `Events`.

Integration tests in `crates/eqx_core/tests/app_lifecycle.rs` cover: (a) `setup` -> `init` -> `update` registration order and reverse-order `shutdown`, with `App::insert_resource` called after `add_module` visible during `setup`; (b) default `Module::name()` returning concrete type names through `dyn Module`; (c) cross-module exact-once messaging when a later-registered module emits in frame `N` and an earlier-registered module consumes in frame `N + 1` with zero duplicates and automatic expiry on frame `N + 2`; (d) `AppExit::Success`, `AppExit::Error`, `Error`-beats-`Success` in one tick, `AppExit` during `setup()` stopping immediately (skipping remaining modules' `setup()`, `Runner::run()`, `init()`, and `shutdown()`), and `AppExit` during `init()` skipping `update()` while running `shutdown()`; (e) empty headless `App::init().run()` returning `AppExit::Success` immediately; (f) custom `Runner` with runner-injected pre-tick events and automatic shutdown on runner return; (g) multiple `App::init()` calls in one process; and (h) invalid lifecycle behavior (panics on `double run`, `tick before init`, duplicate `App::insert_resource`; no-op without re-running `init()` when `init_modules()` is called on a finished `App`).

Compile-fail doctests (`compile_fail,E0277`) verify inserting an `Event` (`AppExit`) into `AppContext::insert_resource` and sending a `Resource` via `AppContext::send_event` fail to compile specifically on the unsatisfied trait bound rather than an import or syntax error.

### Predictions (will pass)

- `FixedStep(Duration::from_millis(16))` over 5 ticks produces `frame_count() == 5`, `delta() == Duration::from_millis(16)`, and `elapsed() == Duration::from_millis(80)` with zero drift.
- With Module A registered before Module B and B emitting 1 event per tick for 3 ticks, A receives 2 events across ticks 1..=3 with 0 duplicates; after 2 `advance()` calls with no sends, retained event count is 0.
- Empty `app.run()` (on an already-initialized `let mut app = App::init()`) exits with `AppExit::Success` in under 10 ms with `app.context().time().frame_count() == 0`, isolating `run()` from Tokio thread-pool startup latency.
- Both `compile_fail,E0277` doctests fail compilation with `E0277` on unsatisfied `Resource` / `Event` trait bounds.

### Falsifying configurations (can fail)

Each invariant check is verified red by a one-line deliberate implementation break run once and reverted:

- Removing `.rev()` in `App::shutdown_modules()` fails the reverse-shutdown integration test.
- Treating `ReadOnly` as writable in `Resources::get_mut` fails the `ResourceAccess` permission-matrix unit test.
- Removing `self.context.events.advance()` in `App::tick()` fails the two-frame expiry test; removing `self.cursor.next_seq = entry.seq + 1` in `EventIter::next()` fails the exact-once test.
- Letting `AppExit::Success` overwrite `AppExit::Error` in `App::poll_exit()` fails the simultaneous-exit test.
- Adding a blanket `impl<T: Send + Sync + 'static> Resource for T {}` fails the `compile_fail` doctest.

### Central mechanism break (whether anything covers it at all)

The central mechanism is `App::tick()` driving `events.advance()` -> `clock.advance()` -> `module.update(&mut ctx)` -> `poll_exit()`. Replacing `App::tick()`'s body with an immediate `return Some(AppExit::Success);` and running `cargo test --workspace` must fail the lifecycle, cross-module messaging, fixed-clock, and custom-runner integration tests.

### Error and edge cases

Covered: duplicate `insert_resource` (`AlreadyExists`), denied `ReadOnly` mutation, denied non-owner removal (`NotPublic`), absent resource reads/removals, repeated `App::init()`, zero-module headless exit, `AppExit` in `setup()` and `init()`, simultaneous `Error` + `Success`, unsent event reads, lagging cursor past expired frames, early iterator `break`, `init_modules()` on finished `App`, and invalid lifecycle panics. Deliberately not covered: interactive GPU rendering in `hello_cube` (manual check below; automated offscreen GPU testing arrives in Stage 0 D1) and concurrent multi-threaded resource/event mutation (Stage 0 runs single-threaded; `Send + Sync` is checked at compile time).

### What only a person can check

Run `cargo run -p hello_cube` from the repo root (with `OUT_DIR` set as currently required until C3), confirm the textured cube renders and responds to camera keys, then press `Escape` or close the window and verify the process exits cleanly with status 0 rather than hanging (~1 minute). No standalone acceptance document or report is owed; this spec and the code are the record.

## 8. Non-goals

- Removing `winit` from `eqx_utils` and defining engine-native keyboard and window signals (owned by Stage 0 task A2).
- Moving `winit`'s event loop into `WindowRunner`, making `WindowDisplay` non-blocking, warning on zero-module windowed startup, and exposing `AppInitConfig` in `equivarx` (owned by Stage 0 task A4).
- Headless script parsing and scripted frame limits (owned by Stage 0 task D1).
- UI input capture flags or consumable input events (owned by Stage 0 task D3 via a `ReadOnly` resource).
- Fixed-timestep simulation accumulators, deferred command queues, ECS, and inter-module parallelism (owned by the Engine Roadmap after Stage 5).
