---
status: accepted
date: 2026-12-25
---

# ADR 0021: One window for every session, with the dock in it

## Context

Each session had a window of its own, and the dock was at the edge of the main monitor ([ADR 0011](0011-one-program-and-a-dock.md)). Outside of full screen, the windows piled up and the dock was far from the one in use.

## Decision

- By default all sessions share one window on the screen, remote desktops and terminals alike. A button of the dock separates them, and brings them back.
- Each session keeps a real window; only one is visible. The next one takes its place, its size and its full screen, then the former one is hidden. One GPUI window with both views would mean writing both again, for the same result on the screen.
- The maximize button leads to full screen for both kinds. A terminal that was only maximized had a title bar, and took the full screen away from the remote desktop that came after it.
- A new session opens where the shared window is, also in full screen, whatever its own settings say. A session over several monitors keeps its own windows.
- When the session on the screen ends, the next one in the order of the dock takes its place.
- By default the dock is at the edge of the session in front, and follows its window. It shows as long as that window is on the screen, also when the user works in another program. It then lies on the window of the session, so what covers one covers the other, and its wave stands still: nothing is drawn. A session in full screen only shows it while it is in front or under the mouse. On Linux that also goes for sessions in a window: the order of the windows belongs to the window manager.
- Another button puts it back at the edge of the main monitor. There it stays as long as a session is open, also over other programs: it is the way back to the sessions. This replaces the rule of ADR 0011.
- Both choices are preferences of the program.
- The cursor of a terminal blinks slowly while what is typed reaches the server, and stays whole during typing. Not when Windows is told that carets do not blink.

## Consequences

- A hidden session keeps its connection and draws nothing. A remote desktop learns the new size of the window when it is shown again.
- The size and the place are the same for every session, also after full screen: one that was hidden in full screen learns them when it comes back.
- Nothing tells when the mouse comes over a window that is not in front: it is looked for eight times a second while a session is open.
- The dock follows a window that is dragged one step behind.
- Two sessions side by side need separate windows. Since [ADR 0022](0022-split-screen.md), they can also share this one.
