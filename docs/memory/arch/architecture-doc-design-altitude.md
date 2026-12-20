---
name: architecture-doc-design-altitude
description: Decided 2026-11-06 (artifact retired 2026-12-20): docs/architecture.md records only design-level facts and changes at design decisions and stage closes
metadata:
  type: feedback
---

`docs/architecture.md` records only what a design decision changes, stands on its own as the single source (the Claude artifact and `docs/architecture.html` template were retired on 2026-12-20 since Claude is rarely used and Markdown/Mermaid renders directly in editors and GitHub), and is revised at design decisions and at each roadmap stage's Close step rather than on routine changes.

**Why:** the owner wants an architecture doc to follow the design without reading code, but worried that frequent edits or mirrored copies would go stale and mislead development. The first version (2026-11-05) kept a hand-mirrored HTML copy beside the markdown and recorded code-level detail (bind group slots, dependency versions, scene contents, known math bugs); routine changes would have falsified that detail, agents read it from the code anyway, and two copies drift.

**How to apply:** before adding a sentence to `docs/architecture.md`, ask whether a routine change could make it false; if so, put it in the code's own docs (a crate's `//!` comment) instead. Never keep a second hand-written copy or external published mirror of its content. If the doc grows large, consider a test that checks its crate graph against `cargo metadata`. Related: [[arch/docs-are-reference-not-changelog]], [[arch/engine-direction]], [[rendering/rendering-first-roadmap]].
