---
status: accepted
date: 2026-12-24
---

# ADR 0011: One program for every session, and a dock

## Context

`mstsc` starts one process for each connection. To go from one full-screen session to another, the user leaves full screen or minimizes. A list of the open sessions needs one program that knows them all.

## Decision

- One process per user session of Windows. A later start gives its command line to the first one through a message-only window (`WM_COPYDATA`) and ends. Windows itself stops a program with fewer rights from sending to one with more. If the first one does not answer within 5 seconds, the new one runs on its own. `--demo`, `/?`, `/l` and `/uninstall` always do.
- The command line never contains a password, so neither does this message. A `.rdp` file that comes this way still asks before connecting. `/admin`, `/public`, `/prompt`, `/restrictedAdmin` and `/remoteGuard` belong to one connection, not to the program.
- One attempt to connect at a time, any number of open sessions. The end of one never touches the others. The main window comes back after the last one.
- The dock is a crate of its own that knows nothing of sessions: `app` gives it names and logos, and gets events back.
- It is one transparent window as high as the main monitor, cut with `SetWindowRgn` to what is drawn. Everywhere else the mouse reaches the session. It never takes the keyboard (`WS_EX_NOACTIVATE`, `MA_NOACTIVATE`).
- At rest it is a small orange wave at the edge, in every style. It ripples for 2.4 seconds every 8, and draws nothing in between.
- The dock is there from the first session on, and only while one of our windows is in front.
- `Alt+1` to `Alt+9` go to that tile of the dock, as a click does, only when there are several. With one, the remote computer gets them. Only the left Alt: the right one is AltGr, which types characters. The keys count by their place, so no Shift is needed on a French keyboard. (Until 0.12: `Ctrl+Alt+Left` and `Ctrl+Alt+Right`.)
- The remote computer never gets `Alt+S`, which opens the stats, nor these digits. Before Alt is released it gets a press of Ctrl, or it would open a menu.
- Between two full-screen sessions on one monitor, the new picture pushes the old one away in 220 ms. Not when Windows is told to have no animations.
- A session behind another full-screen one keeps its connection and draws nothing.

## Consequences

- A crash ends every session. They stay open on their servers, as after a lost connection.
- An update waits until the last session is closed. Until then the dock shows a dot.
- `win::overlay` and `win::foreground` call Windows in ways that call our windows back: always from a task, never during a GPUI update.
