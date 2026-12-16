# Rendering

Rendering roadmap priorities, graphics design choices, and measured findings across rendering stages.

## Memories

- [Roadmap sequencing and engine/game split](rendering-first-roadmap.md) -- Stage 0 plus Engine Milestone 1 (greybox foundation and stable interface, with Rust+scripting open) run first, then `Equivarx` rendering and external `occ` advance in parallel (updated 2026-12-16)
- [wgpu and inspector baseline](wgpu-and-inspector-baseline.md) -- adopt egui (egui-wgpu + egui-winit 0.38) for the dev inspector, baseline wgpu 30.0 + winit 0.30, and confirm wgpu 30 still has no async compute (2026-12-02)
