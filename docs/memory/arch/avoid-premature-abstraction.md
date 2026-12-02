---
name: avoid-premature-abstraction
description: OWNER RULE (carried over from Glade, 2026-10-09; reworded 2026-12-01): default to keeping single-use code with its caller; do not extract or merge merely because code sits in the same layer or reads similar data -- propose any upfront abstraction to the owner first
metadata:
  type: feedback
---

Default to keeping single-use code with its caller. Do not extract a helper or merge two subsystems just because they sit in the same layer or read similar data. Wait until a second real caller needs the same behavior -- or, if an upfront shared interface is genuinely warranted (such as core runtime plumbing), propose it to the owner with the tradeoff rather than abstracting silently.

**Why:** when only one caller exists, any "general" interface is really guessed around that one caller's shape, and merging distinct subsystems (such as close mist and far mist) over superficial similarity creates brittle coupling. At the same time, keeping this as a calibrated default rather than an absolute wall avoids copy-pasting boilerplate when a shared primitive is genuinely justified and approved.

**How to apply:** during design and refactoring, leave single-use helpers and narrow implementations in place rather than generalizing them "just in case" (for example, keep single-window handling simple until a second window is needed, and keep internal modules inside `eqx_core` rather than splitting out `eqxc_*` sub-crates prematurely). Before creating an upfront shared abstraction with only one consumer, state the tradeoff and get the owner's go-ahead.
