---
status: accepted
date: 2026-12-27
---

# ADR 0025: HyperGlass for everybody, and the look of Rusty Files beside it

## Context

ADR 0024 brought HyperGlass and the look of [Rusty Files](https://github.com/gelenmedya/rustyfiles) to the add-on only. Many who use both programs have RUSTY-RDC installed by itself, and want the two to match there too.

## Decision

- HyperGlass is a material of the Rusty style, in every RUSTY-RDC for Windows. Its five values, frost, tint, edge refraction, color saturation and surface wash, have the names, the range and the defaults of Rusty Files. How far the surfaces cover the glass follows its `glass_washes`.
- The sliders take the place of the cards above them while they are open: the window keeps its size.
- Moving a slider changes the glass that is there. It is not made again.
- Where HyperGlass does not work, the windows get acrylic, and the GitHub tab says so. Choosing it again tries again: a monitor may have come back. The program also tries again by itself after 5 seconds, 30 seconds and 2 minutes, as Rusty Files does.
- Until the glass has its first picture, the window has acrylic: a see-through window with nothing behind it shows the desktop as it is.
- The "Rusty Files" style also appears in a RUSTY-RDC that is not the add-on, when `%LOCALAPPDATA%` has both Rusty Files and its `look.json`. It is the default there for who never chose a style. A choice made before stays.
- There, the language stays that of RUSTY-RDC: only the add-on follows the one of Rusty Files.
- `--demo` does not read the look of the computer: its pictures have to be the same everywhere.
- `/material:` chooses the material for one run.

## Consequences

- The file of Rusty Files is read, never written. If Rusty Files goes away, the style goes with it at the next start.
- `rf-glass` runs in the program of everybody, not only in the add-on. It starts only when it is chosen.
- The title bar is drawn by Windows and stays opaque over the glass.
- Linux has no HyperGlass.
