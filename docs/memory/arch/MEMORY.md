# Architecture, direction, and working rules

Repository-wide engine direction, owner rules, and documentation conventions. Read alongside the active category index before starting work.

## Memories

- [Engine direction](engine-direction.md) -- restart Equivarx on wgpu; the owner owns design and predictions while agents write the code (2026-10-30)
- [Avoid premature abstraction](avoid-premature-abstraction.md) -- OWNER RULE: default to keeping single-use code with its caller; do not extract or merge over same layer/similar data; propose upfront abstractions to the owner first
- [Docs are reference, not changelog](docs-are-reference-not-changelog.md) -- documentation of code is reference, revised in place and never appended to
- [Architecture doc at design altitude](architecture-doc-design-altitude.md) -- docs/architecture.md holds only design-level facts, is its artifact's single source, and changes at design decisions (2026-11-06)
- [Content as code](content-as-code.md) -- game content is authored as code by agents, not in Blender; shader-only and generated-frame rendering rejected (2026-11-11)
