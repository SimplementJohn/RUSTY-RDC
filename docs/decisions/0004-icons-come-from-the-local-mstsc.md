---
status: accepted
date: 2026-12-23
---

# ADR 0004: Icons are read from the local mstsc

## Context

The windows of `mstsc` have an icon beside each group of options, and look wrong without them. Those icons belong to Microsoft: they cannot be in a public MIT repository, nor in our `.exe`.

## Decision

At run time, `crates/win` reads the icons from the `mstsc` files of the computer it runs on. If one is missing, a simple drawing of our own takes its place. No icon from Windows is in the repository, the `.exe` or a release.

Since version 0.2, this is the original style only. The Mica and Rusty styles have icons of our own: dark tiles with drawings of [Lucide](https://lucide.dev) in orange, as SVG files in `crates/ui/ui-kit/assets/icons`.

## Consequences

- The windows look right on every normal Windows, and we distribute nothing that is not ours.
- A Windows update can move or change an icon. The app must work without any of them.
