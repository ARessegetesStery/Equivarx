# Stage 0: The Bench -- Task Tracker

Living outline and bookkeeping checklist for Stage 0 of the rendering roadmap (`docs/roadmap/rendering.md`). Revised in place as tasks complete or scope changes; detailed design specs and per-task acceptance criteria live in dated records under `docs/lodestar/`, and durable cross-session decisions live under `docs/memory/`. Tasks describe what needs to be achieved, independent of concrete Rust interfaces.

## Phase A: Runtime, Dependency Baseline, and Frame Loop Foundation

- [x] **A0. Memory reorganization** -- Split project memory into a two-level layout (`arch/`, `core/`, `rendering/`) with per-category indexes, rewrite the anti-premature-abstraction rule into plain English, update `AGENTS.md`, and record the settled runtime architecture direction.
- [ ] **A1. Core runtime substrate (pending owner review)** -- Implemented `eqx_core` (`docs/lodestar/spec/2026-12-07-a1-core-runtime-substrate-spec.md`, `docs/lodestar/wrap-up/2026-12-07-stage-0-phase-a1-core-runtime-substrate-wrap-up.md`): renamed application crate to core with shared singleton state, exact-once typed cross-module messaging, a frame clock, uniform exit signaling, and a pluggable main-loop host defaulting to headless execution; awaiting owner code review and manual `hello_cube` exit check.
- [ ] **A2. Engine-native signals and input** -- Remove `winit` types from shared utilities, define engine-native keyboard and window signals, and separate transient per-frame events from persistent input state.
- [x] **A3. `wgpu` upgrade and inspector compatibility check** -- Confirmed `egui` (`egui-wgpu` + `egui-winit` 0.38) as the in-window inspector targeting `wgpu 30.0` and `winit 0.30`, upgraded `wgpu` from 26 to 30.0, and re-verified that `wgpu 30` still exposes only a single queue with no async compute.
- [ ] **A4. Windowed host and non-blocking display** -- Move `winit`'s event loop into a dedicated windowed host that translates OS events into native signals, split window/event hosting away from rendering so display runs as a normal non-blocking module, and expose a top-level startup configuration supporting both windowed and headless modes.

## Phase B: Stage 0 Learn, Decide, and Predict

- [ ] **B1. Graphics fundamentals (Learn)** -- Work through how a frame reaches the screen: command encoding, render vs. compute passes, vertex-to-rasterizer-to-fragment flow, depth buffering, GPU vs. CPU timing, and what `wgpu` automates compared to Vulkan or DirectX 12.
- [ ] **B2. Design choices and predictions (Decide + Predict)** -- Settle how structured the pass list should be and which metric the image comparison tool reports, then record Stage 0 performance predictions (which pass in the 3-pass stand-in pipeline costs the most; how timings scale from 1080p to 540p) under `docs/lodestar/`.

## Phase C: Renderer Architecture and Tooling

- [ ] **C1. Decoupled renderer and per-frame description** -- Separate GPU device and surface ownership from the renderer and drive rendering purely from a per-frame description containing only what Stage 0 uses (camera, mesh instances, and time -- no placeholder lights or mist fields until Stages 1 and 2).
- [ ] **C2. Declared multi-pass list** -- Add a lightweight declared pass list covering pass order, inputs/outputs, and screen-size-dependent textures, exercised by a concrete 3-pass stand-in pipeline: (1) main scene pass into an offscreen color + depth target, (2) present/blit pass from offscreen color to the swapchain (windowed only; headless reads back the offscreen target directly), and (3) inspector UI overlay pass (windowed only).
- [ ] **C3. Shader workflow** -- Support sharing WGSL code across files, live WGSL hot reload without restarting, and clean shader/asset path resolution that does not require manually setting `OUT_DIR`.
- [ ] **C4. GPU pass timing** -- Instrument each declared pass with GPU timestamp queries so the engine reports per-pass GPU cost alongside CPU frame time.

## Phase D: Headless Bench, Live Inspector, and Route Segment

- [ ] **D1. Headless offscreen bench** -- Render the offscreen target on a fixed clock with a scripted camera writing poses directly into the per-frame description, exporting PNG frames and per-pass JSON timings in one command.
- [ ] **D2. Image comparison tool** -- Build the automated visual diff and metric checker using the metric chosen in B2 to verify deterministic output and future rendering stages.
- [ ] **D3. In-window inspector** -- Wire the inspector UI overlay pass inside the window for tweaking live parameters and toggling debug views.
- [ ] **D4. Reference route segment 1** -- Build the stand-in scene for the first segment of the reference camera route so the 3-pass bench has representative geometry to time and inspect.

## Phase E: Stage 0 Compare and Close

- [ ] **E1. Verify and compare** -- Verify measured exit criteria (one-command headless capture and timings, reproducible static-scene output within tolerance, live shader hot reload), compare per-pass timings against B2 predictions, and inspect a captured frame in a GPU debugger.
- [ ] **E2. Close Stage 0** -- Update `docs/roadmap/rendering.md`, `docs/architecture.md` (and flag its artifact for republishing), and `docs/memory/` with what landed.
