---
status: accepted
date: 2026-12-24
---

# ADR 0016: Charts that stay on the screen

## Context

The panel of the stats covers a part of the desktop. Users want to keep an eye on one or two charts while they work.

## Decision

- Each chart of the panel has a pin. A pinned one stays on the main window: the curve and a small icon, no text and no number.
- While the panel is open, the user drags each chart to any place, also over the panel. Once it is closed they stay there, and the mouse goes through them: they never take a click from the remote computer.
- A place is a part of the room in the window, so a chart is never outside of a smaller one.
- A chart that was never moved is in a corner: the bottom left one, or the one chosen in an older version.
- The charts and their places are saved for every later session.
- The measures run while the panel is open or a chart is pinned, and stop otherwise (see ADR 0008).

## Consequences

- With a pinned chart, every open session pings its computer once a second.
- Another session that is open already keeps its own charts. The choice reaches the next one that opens.
