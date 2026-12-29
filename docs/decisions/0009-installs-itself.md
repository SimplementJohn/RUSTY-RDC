---
status: accepted
date: 2026-12-24
---

# ADR 0009: The program installs itself, and `.rrdp` files

## Context

Saved connections have the icon of `mstsc`, and the program is a single `.exe` that lives where it was downloaded. Since Windows 8, only the user can choose what opens a kind of file: a program that writes the choice itself is ignored or reset.

## Decision

- No separate installer. A button of the GitHub tab copies the program to `%LOCALAPPDATA%\Programs\RUSTY-RDC`, for the current user, and registers it. Its updates go on as before.
- The program is offered for `.rdp` files, and a button opens the page of the Windows settings where the user can choose it.
- `.rrdp` is an extension of our own, with the content of an `.rdp` file, or a group of computers (ADR 0012). It opens with RUSTY-RDC without a choice. "Save As" still proposes `.rdp` first, because `mstsc` opens it.
- "Uninstall" in the Windows settings runs `rusty-rdc.exe /uninstall`. The settings, connection files and sign-ins of the user stay.

## Consequences

- Everything written is under `HKEY_CURRENT_USER`: our own keys, one value in `.rdp\OpenWithProgids` and one in `RegisteredApplications`.
- `mstsc` does not know `.rrdp`. Rename the file to `.rdp` to use it there.
- A running program cannot delete itself. Uninstalling moves it to the temporary folder.
