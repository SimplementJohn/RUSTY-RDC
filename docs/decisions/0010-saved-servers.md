---
status: accepted
date: 2026-12-24
---

# ADR 0010: Saved servers

## Context

`mstsc` keeps one set of settings and a list of recent names. People who connect to several computers keep `.rdp` files in a folder, which show neither what they are nor who signs in. The project had ruled out managing many connections because `mstsc` does not have it.

## Decision

- A tab of its own, "Servers", with a card for each: name, colour, logo. The main window opens on it as soon as there is one, except in the original style, which starts as `mstsc` does. There are no folders or groups: a search field finds a card.
- Each server is an `.rdp` file in `%APPDATA%\RustyRDC\servers`, with every setting of the connection. The name, colour, logo and place are keys of our own that `mstsc` ignores. "Export" leaves them out.
- The password is in the Windows Credential Manager under `RustyRDC/saved/<id>`, so that two cards can be the same computer with two accounts. Without one, the sign-in saved for the computer is used.
- A picture of the user is decoded with limits, made small and saved again as PNG next to the file. SVG is refused.
- After the first session with a computer that is not saved, a strip proposes to save it. Once for each computer.

## Consequences

- A card never changes by connecting. "More settings" opens the usual tabs, which save on request.
- The names and order of the logos and colours are saved: they can be added to, not changed.
- Copying the folder to another computer brings the servers without their passwords.
