---
status: accepted
date: 2026-12-26
---

# ADR 0022: Several sessions side by side in one window

## Context

Sessions share one window and only one of them shows ([ADR 0021](0021-one-window-for-every-session.md)). To see two at once, the user had to separate the windows and place them by hand.

## Decision

- Up to four sessions share the window: two columns, each with one or two rows. Remote desktops and terminals mix.
- "Split screen" in the menu of a tile of the dock starts it, half and half with the session that is shown. A tile dragged out of the dock lands where the mouse is: an edge gives half of the window, a corner a quarter, the middle of a session its place. An orange zone shows it before. The title of a session is dragged the same way.
- While a session of the split screen is dragged, a round bin shows at the bottom. It only takes the session out of the split screen, which stays connected. Ending it is "Disconnect", as before.
- What is between two sessions changes their sizes; a double-click makes them equal again.
- A click on a session outside of the split screen shows it alone. A click on one of the split screen brings all of it back.
- The window around them, the host, is a window of its own, in `crates/ui/split`. It draws the titles, the frames and what is between. The sessions keep their windows, without a frame, **owned** by the host: Windows minimizes them and keeps them above it together, and the taskbar has one button.
- The host places them inside its own messages, all at once (`win::group`), so that they never trail behind it while it is dragged. Making them children would have been simpler, but Windows does not activate a child window, and GPUI and the capture of the keyboard count on that.
- The host has no use for the keyboard: it passes it to the session used last, once the mouse button is up.
- Full screen is for all of them. The buttons of the window are then in the line of the titles, so there is no bar over a picture.
- Closing the host would end several sessions at once: it asks first.

## Consequences

- A remote desktop asks its server for the size of its place, as in any window. A server that cannot change it gets its picture scaled.
- A session over several monitors has to come back to one first. A message says so.
- Not on Linux: the window manager puts frames around windows and orders them. Nothing offers the split screen there.
- The split screen is not remembered between two starts.
