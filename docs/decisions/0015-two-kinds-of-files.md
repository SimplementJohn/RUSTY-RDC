---
status: accepted
date: 2026-12-24
---

# ADR 0015: Two kinds of files, and the user chooses

## Context

A saved server has a name, a colour, a logo, tags and a note. `mstsc` has no place for them, and no `.rdp` file holds several computers. "Export" wrote an `.rdp` file and dropped the rest without a word.

## Decision

- Saving a server to a file first asks which kind. `.rrdp` comes first and keeps everything but the note, which may be private: the file may be given away. `.rdp` has the connection settings only, and `mstsc` reads it. Each choice says what it keeps.
- A `.rrdp` file with the look of one server is a group of one (ADR 0012), so there is no third format.
- A group is saved with the extension `.rrdp`, whatever the user types. If that name exists, Windows asks before it is replaced.
- "Save As" of the launcher first proposes one `.rrdp` file with every saved server, and the computer of the tabs if it is not one of them. The window of a group opens, where the user unticks some. If the tabs have other settings than the saved server for the same connection, they are in the list too, not ticked. With more servers than a file can hold, 30, nothing is ticked and the choice says so. The other choice is an `.rdp` file with the computer of the tabs. With a single computer in all, it offers both extensions at once, `.rdp` first: there is nothing to lose.

## Consequences

- A `.rrdp` file of one server opens as a group with one computer.
- Version 0.5 and older do not read groups.
