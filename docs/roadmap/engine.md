# Engine Roadmap

Living plan for Equivarx's non-rendering engine systems and the boundary between Equivarx and the external game repository (`occ`, at `C:\_azima\occluscence\occ`). Revised in place as milestones complete or requirements from `occ` evolve; point-in-time specs and wrap-ups live under `docs/lodestar/`, and durable cross-session decisions live under `docs/memory/`.

## 1. Scope and sequencing

Equivarx's rendering roadmap (`docs/roadmap/rendering.md`) and this engine roadmap interlock at one key handoff point:

1. **Rendering Stage 0 (`docs/roadmap/rendering/stage-0.md`)** builds the core runtime substrate, native signals, non-blocking windowed/headless hosts, decoupled per-frame renderer, GPU timing, headless bench, image diff tool, and `egui` inspector.
2. **Engine Milestone 1 (below)** runs immediately after Stage 0 to bring Equivarx to the minimal stable foundation needed for greybox prototyping of Occluscence.
3. **Parallel co-development** begins once Engine Milestone 1 lands: `occ` depends on an `equivarx` checkout to start game/puzzle design and playtesting immediately on greybox placeholders, while `Equivarx` advances through Rendering Stages 1 to 7 in graphics-learning and reference-verified order (revising engine priorities only when concrete game needs call for it).

Each milestone follows the same structured `Learn -> Decide -> Predict -> Build -> Compare -> Close` workflow used in `docs/roadmap/rendering.md` where applicable.

## 2. Standing principles

Settled with the owner on 2026-12-16:

- **Stable, additive engine boundary.** Minimizing game-side refactors as Equivarx evolves is a first-class design constraint. Enforce a curated `equivarx` facade boundary (replacing wholesale `pub use eqx_<crate>` re-exports with curated `wgpu`/`winit`-free submodules so internal window and GPU plumbing never leaks to `occ`), opaque handles paired with declarative per-frame submission, and additive public struct/enum evolution (`#[non_exhaustive]` on public enums/configs -- including existing `eqx_core` enums before Milestone 1 freezes the boundary -- plus defaults/builders) so Rendering Stages 1 to 7 and later engine upgrades stay backwards-compatible for `occ`.
- **Rewind-ready substrate in `Equivarx`; time mechanics in `occ`.** Do not hardcode Occluscence-specific time/history subsystems (stabilizers, rails, mist time-rate formulas) into `eqx_core`. Instead, keep Milestone 1's engine services rewind-safe by construction: deterministic `(tick, input_snapshot)` stepping, stateless/externally-driven collision queries and declarative render submission, and no hidden non-rewindable simulation state inside engine modules, so `occ` can implement state caching, snapshots, and time-reversal logic cleanly (e.g., via game-authored modules/resources).
- **Rust plus scripting with Rust-owned authoritative state.** Do not assume the entire game will be written in Rust, because pure-Rust game iteration slows down as the project grows. A Rust base paired with a scripting language for complex game behavior (similar in spirit to GDExtension plus GDScript) is an explicit design option to evaluate in Milestone 1, subject to one standing constraint: **authoritative, rewindable game state must be stored as plain snapshotable data on the Rust side**, with scripts acting as stateless logic operating on that data (or handling non-rewound orchestration), rather than owning opaque VM-heap simulation state that cannot be cheaply snapshotted, rewound, or replayed deterministically.
- **Single macro mist-density field across gameplay and rendering.** Greybox in Milestone 1 uses simple placeholder volumes rendered translucently without prematurely designing Stage 2-3's volumetric density schema. Once volumetric mist rendering arrives in Rendering Stages 2 to 4, both CPU gameplay (`occ`, mapping density to local time-rate/direction) and GPU rendering (`Equivarx`) consume the same authored macro mist-density field description submitted per frame, while GPU-only fluid/noise detail stays bounded so the readable visual edge never drifts from the CPU boundary.
- **Defer concrete interface and acceptance criteria until Milestone 1 starts.** Do not prematurely freeze Engine Milestone 1's concrete APIs or acceptance criteria while Stage 0 is still in flight. The milestone below is a rough outline; the owner will decide the interface shape, scripting split, simulation time model, and acceptance criteria when starting Milestone 1.
- **Keep `Equivarx` standalone-testable.** Because `occ` lives in a separate repository and evolves independently after Milestone 1, `Equivarx` keeps its own internal reference route and test scenes so every engine and rendering stage remains verifiable without requiring an `occ` checkout.
- **Avoid premature abstraction.** Build only what greybox prototyping actually needs in Milestone 1 (`docs/memory/arch/avoid-premature-abstraction.md`); keep heavy engine infrastructure deferred until profiling or game complexity earns it.

## 3. Engine Milestone 1 (Draft): Greybox Foundation and Stable Game Interface

**Status.** Rough outline only. Acceptance criteria, concrete interfaces, and a per-task tracker (`docs/roadmap/engine/milestone-1.md`) will be settled by the owner after Rendering Stage 0 closes.

**Goal.** Reach the minimal engine capability and stable game-facing interface needed for greybox prototyping of Occluscence in `occ`, so engine development and game development can then proceed in parallel across repositories.

**Candidate scope (to be refined at milestone start):**

- **Fixed-timestep simulation, tick-snapshot input, and variable-rate rendering.** Add a deterministic fixed-dt simulation step (`fixed_update` accumulator) and render interpolation alpha to `eqx_core`, explicitly reconciling `eqx_core`'s event-buffer rotation (`advance_events()`) and input latching with `0..N` fixed steps per render tick so every simulation tick reads exactly one deterministic input snapshot (`occ/Impl-Doc.md` rule) without dropping presses on 0-step frames or double-delivering them on multi-step frames.
- **Code-authored geometry and stateless basic collision from one description.** Pull the first "content as code" parametric geometry builder ahead of Rendering Stage 1 and pair it with stateless/externally-driven collision queries (raycasts, shape sweeps, or simple primitive collision) so rooms, mist boundaries, and stabilizer zones derive meshes and collision shapes from one source without introducing hidden non-rewindable physics state in the engine.
- **Greybox visual baseline.** Extend Stage 0's per-frame render description additively with simple readable shading (for example directional plus hemisphere lighting, without full PBR, shadow maps, HDR, or TAA), alpha-blended placeholder volumes (mist walls, stabilizer radii, rail channels), debug lines/gizmos, and an engine-wrapped `egui` developer/placeholder UI hook (avoiding exposing raw `egui::Context` directly if it would couple `occ` to `wgpu`'s semver bumps or block scripting).
- **Stable game-facing interface and scripting boundary.** Finalize curated `equivarx` facade exports and `#[non_exhaustive]` coverage (including existing `eqx_core` enums), define the minimal stable interface `occ` builds against (covering lifecycle, tick-snapshot input, fixed-step updates, handle/render submission -- keeping optional previous-frame transforms or stable instance IDs in mind so Stage 1 TAA motion vectors plug in cleanly -- collision, and debug overlays), and settle the Rust vs. Rust-plus-scripting split under the Rust-owned authoritative state rule.

**Owner decides (at milestone start):**

- The game's simulation time model (direct evaluation from local time `f(t_local)` vs. recorded state snapshots vs. hybrid) and how `occ` modules/storage handle state caching and history on top of `Equivarx`'s rewind-ready substrate.
- Rust-only vs. Rust base plus scripting language for game logic (and which scripting runtime or binding boundary to adopt if split, keeping authoritative rewindable state as plain Rust-side data).
- Concrete shape of the stable engine/game interface (including UI overlay wrapping and instance identity for future TAA) and additive evolution rules.
- How code-authored content describes shape and where it lives (Rust, scripts, or runtime data).
- Concrete acceptance criteria and exit checks for Milestone 1 (including whether to introduce `proptest` as a `dev-dependency` for property-based testing of `fixed_update` input latching, rewind/replay determinism, and code-authored geometry/collision invariants).

## 4. Later engine milestones (deferred beyond Milestone 1)

These systems stay explicitly out of Milestone 1 so they do not delay greybox prototyping; pull them in later only when `occ` or profiling calls for them:

- **Job system and multithreaded simulation/render extraction.** The game's CPU tick is about 0.1 ms (`occ/docs/memory/shroud-next-steps.md`), so single-threaded fixed-tick plus rendering has ample headroom for now.
- **World model / ECS.** Keep entity and gameplay state owned by `occ` (stored as plain snapshotable Rust-side data rather than inside an opaque scripting VM heap) until real entity complexity proves a general-purpose ECS pays for itself.
- **Audio and shipping game UI.** `egui` covers developer tuning and placeholder note/HUD overlays during greybox; audio and shipping UI slot in independently later.
- **Shared gameplay/engine infrastructure as discovered.** Deterministic state-recording/replay utilities, spatial queries, or CPU-owned time-rate field primitives that prove useful across both `occ` and `Equivarx` (for example feeding reversed frame descriptions into Rendering Stage 6) are added incrementally when concrete game prototypes define their exact needs.
