---
status: accepted
date: 2026-12-23
---

# ADR 0007: Three styles

## Context

The windows of RUSTY-RDC look like those of `mstsc`. Some users also want a look closer to Windows 11, such as that of [Rusty Files](https://github.com/gelenmedya/rustyfiles).

## Decision

- The original style looks like `mstsc`, in the blue of Windows, light or dark.
- "Mica", the default since version 0.2, has the same layout with the orange of the logo, our icons and Mica behind it. Its material is fixed.
- "Rusty" keeps the same layout, 1.25 times larger, with Segoe UI, rounded cards, the accent colour of Windows and Mica, Mica Alt or acrylic behind the window. The GitHub tab chooses the style, the material and its opacity.
- One set of views draws all three. `ui-kit/src/theme.rs` holds every difference in colour and size.
- The window of a session never gets a material: only the remote picture matters there.
- Nothing is copied from Rusty Files. Its glass effect is not included: it is an engine of its own, larger than all of our interface.

## Consequences

- Views use `theme::dp` instead of `px`.
- Windows older than 11 22H2 has no materials: the windows then have a plain colour.
