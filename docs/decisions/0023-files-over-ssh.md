---
status: accepted
date: 2026-12-26
---

# ADR 0023: The files of an SSH server

## Context

A terminal alone does not move files: users opened a second program, and signed in again, for that.

## Decision

- SFTP in a channel of the connection that is there: no second sign-in, no second question about the key. The channel opens only when the user asks for files.
- `russh-sftp` speaks the protocol: it comes from the same family as `russh`, and is under the Apache licence. No type of it leaves `crates/ssh`. Its `raw-string` option keeps the names that are not UTF-8.
- One panel beside the text, not two lists of files: files come from the file manager of the user, by a drop or a dialog, and go to the Downloads folder.
- One transfer at a time, in the order they were asked for. Inside it, 16 files go together and up to 64 pieces of a file are on their way: with 40 ms to the server, 100 small files take 2 s instead of 31, and 100 MB go there in 5 s instead of 16 (`how_fast_files_go` in `crates/ssh/src/tests.rs`).
- What is transferred is written beside its place, as `.name.*.part`, and takes its name once it is complete. The server replaces the old file in one step when it can (`posix-rename@openssh.com`), else the old one steps aside until the new one has its name. A replaced file keeps its rights, and one that is reached through a link is replaced where the link leads.
- Nothing on the server is replaced without a question. On this computer nothing is replaced at all: the new file gets a number.
- Names from the server are not trusted. Characters that lead to another folder, a stream or a device of Windows are replaced, and those that turn text around do not show.
- Inside a folder, links are left out in both directions: they could lead back up, or out of the folder. The panel says how many.

## Consequences

- On a slow line, what is typed waits behind a large transfer.
- A transfer that stops starts again from the beginning.
- The panel does not rename, delete or change rights: the terminal is beside it.
- Files cannot be dragged from the panel to a folder of this computer. That needs files that Windows asks for only at the drop.
