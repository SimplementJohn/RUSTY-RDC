---
status: accepted
date: 2026-12-25
---

# ADR 0019: The clipboard has its own thread

## Context

When a program here asks for what the remote computer copied, Windows sends `WM_RENDERFORMAT` to the window that owns the clipboard and expects the data before the call returns. `ironrdp-cliprdr-native` waits up to 10 seconds for the answer of the server. That window was on the thread of our windows, so everything stopped meanwhile. It does not take a paste: the clipboard history of Windows and screenshot tools read the clipboard by themselves.

## Decision

- Each session opens its clipboard on a thread of its own, with its own message loop and OLE.
- Ending the session tells the thread to end and does not wait for it.
- What the user copies here is announced to the server at once, also while one of our windows is in front. The library can wait until our windows are no longer in front, but only the thread of those windows learns that.

## Consequences

- A server that does not answer delays only the program that reads the clipboard.
- With several sessions open, what is copied in one can be pasted in the others.
