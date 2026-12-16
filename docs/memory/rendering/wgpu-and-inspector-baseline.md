---
name: wgpu-and-inspector-baseline
description: Settled 2026-12-02: adopt egui (egui-wgpu + egui-winit 0.38) for the in-window developer inspector, baseline wgpu 30.0 + winit 0.30, and keep the additive single-queue frame budget (no async compute in wgpu 30)
metadata:
  type: project
---

Settled 2026-12-02 during Stage 0 task A3 (`docs/roadmap/rendering/stage-0.md`): adopt immediate-mode `egui` (`egui-wgpu` + `egui-winit`, 0.38 series) for the in-window developer inspector (wired in Stage 0 task D3), and baseline `wgpu` on `30.0` alongside `winit 0.30`. Re-checked `wgpu 30.0` on 2026-12-02: `gfx-rs/wgpu#1066` remains open and `wgpu` still exposes only a single `wgpu::Queue` with no native async compute, so the additive sequential frame budget in `docs/roadmap/rendering.md` stands.

**Why:** Immediate mode gives single-source-of-truth state and minimal boilerplate for a live tuning overlay that changes every stage, avoids C++ FFI (`imgui-rs`) and retained-mode state-sync ceremony (`iced`), and `egui-wgpu 0.38.0` / `egui-winit 0.38.0` match `wgpu 30.0` and `winit 0.30` directly with no version lag. Shipping game UI (note text, menus) stays deferred to later engine milestones in `docs/roadmap/engine.md` (with `egui` covering developer and early greybox overlays in the meantime), where a retained-mode library or minimal custom layer can be evaluated if complex animated layouts are ever needed.

**How to apply:** Add `egui`, `egui-wgpu`, and `egui-winit` (`0.38`) in Stage 0 task D3 without changing the `wgpu 30.0` / `winit 0.30` baseline. Keep `egui` scoped to developer tuning and debug views rather than building a general shipping UI system on it prematurely. Keep budgeting GPU passes sequentially unless a future `wgpu` release adds multi-queue support or measurements prove async compute is needed. Related: [[arch/engine-direction]], [[arch/avoid-premature-abstraction]], [[rendering/rendering-first-roadmap]].
