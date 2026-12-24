---
status: accepted
date: 2026-12-24
---

# ADR 0016: Charts that stay on the screen

## Context

The panel of the stats covers a part of the desktop. Users want to keep an eye on one or two charts while they work.

## Decision

- Each chart of the panel has a pin. A pinned one stays in a corner of the main window: the curve and a small icon, no text and no number.
- The mouse goes through it, so it never takes a click from the remote computer.
- The charts and the corner are saved for every later session.
- The measures run while the panel is open or a chart is pinned, and stop otherwise (see ADR 0008).

## Consequences

- With a pinned chart, every open session pings its computer once a second.
- Another session that is open already keeps its own charts. The choice reaches the next one that opens.
