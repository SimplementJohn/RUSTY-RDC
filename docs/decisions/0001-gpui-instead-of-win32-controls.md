---
status: accepted
date: 2026-12-23
---

# ADR 0001: The interface uses GPUI instead of Win32 controls

## Context

The windows must look like those of `mstsc`, which is made of Win32 dialogs and common controls. Win32 controls from Rust would look right for free, but need a lot of `unsafe` code, are hard to test, and still leave the remote picture to be drawn separately. GPUI draws everything itself on the GPU, in safe Rust, but has none of these controls.

## Decision

GPUI draws the launcher, the dialogs and the session window. The controls are drawn again in `crates/ui/ui-kit`, measured on the real `mstsc`. Win32 is used only where GPUI has no answer, behind safe functions in `crates/win`: file dialogs, scan codes, keyboard hook, icons.

## Consequences

- One way to draw everything.
- We maintain our own controls, with keyboard use, focus and scaling. A difference from `mstsc` is our bug.
- `mstsc` has a light theme only. We add a dark one, see 0006.
- The remote picture is cut in tiles, so that only changed parts go to the GPU.
