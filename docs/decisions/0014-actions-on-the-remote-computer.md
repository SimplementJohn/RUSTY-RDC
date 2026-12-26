---
status: accepted
date: 2026-12-24
---

# ADR 0014: Actions on the remote computer

## Context

Restarting a remote computer, locking it or raising its frame rate takes a walk through its menus. RDP has no message for any of it. The other ways, such as WMI or remote services, need open ports, administrator rights and a second sign-in.

## Decision

- The menu of a session in the dock has Task Manager, Ctrl+Alt+Del, Lock, 60 pictures a second, Restart and Shut down.
- They go through the keyboard of the session: the "Run" window (Windows+R), a fixed command typed as Unicode characters, a few at a time, then Enter. Nothing new is opened on the network, and the rights are those of the remote user.
- The session comes to the front first. Restart, Shut down and 60 pictures a second ask before.
- Commands are constants of the program. Nothing from a file or a server goes into them. A text is sent whole or not at all.
- Restart and Shut down do not force programs to close: unsaved work can hold them back.
- 60 pictures a second is `DWMFRAMEINTERVAL` = 15, the most Microsoft documents. The command goes out with Ctrl+Shift+Enter: Windows asks for administrator rights in the session, and only the user answers. Until 0.13 it was a longer PowerShell command, which could arrive in parts.

- An SSH server has a menu too: a new connection, system information, processes, the log, updating the packages, Restart and Shut down. They are typed in its terminal, after what waited on the line is cleared, so the user sees them and answers `sudo` there. The command itself finds what the server has (`apt`, `dnf`, `yum`, `zypper`, `pacman`, `apk`, `brew`) and never says yes in place of the user.
- Nothing is typed while a full-screen program, such as an editor, fills the terminal: the user is told.

## Consequences

- It needs an unlocked Windows desktop where "Run" is allowed. If "Run" does not open within two seconds, the text goes to the window in front there.
- Before Windows 10 1803 and Windows Server 2019, Ctrl+Shift+Enter in "Run" is a plain Enter. The 60 pictures then need an account with full rights, such as the built-in Administrator.
- In a terminal, a program that reads lines without filling the screen, such as `python`, gets the command instead of the shell.
- A server without `sh`, such as a Windows or a switch, answers that it does not know the command.
- We do not see whether the command worked. The user does.
- To go back to 30 pictures a second, delete the value `DWMFRAMEINTERVAL` under `HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations`.
