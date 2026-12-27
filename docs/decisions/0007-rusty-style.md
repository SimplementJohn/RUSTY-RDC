---
status: accepted
date: 2026-12-23
---

# ADR 0007: Three styles

## Context

The windows of RUSTY-RDC look like those of `mstsc`. Some users also want a look closer to Windows 11, such as that of [Rusty Files](https://github.com/gelenmedya/rustyfiles).

## Decision

- "Original (Windows)" looks like `mstsc`, in the blue of Windows, light or dark, with the icons of `mstsc`.
- "Original (Rewind)" is the same with our own icons. It is the default since version 0.16: the window everybody knows, and still ours. Who chose a style before keeps it.
- "Rusty" keeps the same layout, 1.25 times larger, with Segoe UI, rounded cards, the accent colour of Windows and Mica, Mica Alt or acrylic behind the window. The GitHub tab chooses the style, the material and its opacity. It was the default from version 0.10 to 0.15.
- A third style, "Mica", had the layout of the original one in orange. It was the default from version 0.2 to 0.9 and is gone: Mica is a material of the Rusty style. Who used it gets the Rusty style.
- The dock and the connection bar lie over a remote desktop, not beside windows of Windows: they look the same in every style.
- One set of views draws them all. `ui-kit/src/theme.rs` holds every difference in colour and size.
- The window of a session never gets a material: only the remote picture matters there.
- Nothing is copied from Rusty Files. Its glass effect is not included: it is an engine of its own, larger than all of our interface. (Changed since: the add-on has it with ADR 0024, and the Rusty style with ADR 0025.)

## Consequences

- Views use `theme::dp` instead of `px`.
- Windows older than 11 22H2 has no materials: the windows then have a plain colour.
