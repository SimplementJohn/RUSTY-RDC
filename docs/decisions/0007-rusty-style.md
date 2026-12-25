---
status: accepted
date: 2026-12-23
---

# ADR 0007: Two styles

## Context

The windows of RUSTY-RDC look like those of `mstsc`. Some users also want a look closer to Windows 11, such as that of [Rusty Files](https://github.com/gelenmedya/rustyfiles).

## Decision

- The original style looks like `mstsc`, in the blue of Windows, light or dark.
- "Rusty" keeps the same layout, 1.25 times larger, with Segoe UI, rounded cards, the accent colour of Windows and Mica, Mica Alt or acrylic behind the window. The GitHub tab chooses the style, the material and its opacity. It is the default.
- A third style, "Mica", had the layout of the original one in orange. It was the default from version 0.2 to 0.9 and is gone: two looks are easier to choose from, and Mica is a material of the Rusty style. Who used it gets the Rusty style.
- The dock and the connection bar lie over a remote desktop, not beside windows of Windows: they look the same in both styles.
- One set of views draws both. `ui-kit/src/theme.rs` holds every difference in colour and size.
- The window of a session never gets a material: only the remote picture matters there.
- Nothing is copied from Rusty Files. Its glass effect is not included: it is an engine of its own, larger than all of our interface.

## Consequences

- Views use `theme::dp` instead of `px`.
- Windows older than 11 22H2 has no materials: the windows then have a plain colour.
