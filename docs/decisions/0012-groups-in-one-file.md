---
status: accepted
date: 2026-12-24
---

# ADR 0012: Several computers in one `.rrdp` file

## Context

People who work on the same computers every day want them all at once, and want to give the list to a colleague. An `.rdp` file holds one computer.

## Decision

- A `.rrdp` file holds either one computer, as before, or a group. A group starts with the line `[rusty group]`, then has a `[rusty server]` section for each computer: the lines of its `.rdp` file, and its name, colour and logo. It is UTF-8 text.
- The headers are not `key:type:value` lines on purpose. `mstsc` and our versions before 0.6.0 refuse the file, instead of mixing the gateway of one computer with the address of another.
- 30 computers at most, so that the question before connecting can name every one of them, with its gateway. The question also says what the file wants to share, as for one computer.
- No password in the file, as in `.rdp` files. An id in the file is ignored. The password of a saved server serves only when the address, the user name, the gateway and the level of authentication are the same.
- The computers are connected one after the other. Each keeps its place in the dock after its session ends, without a dot: a click connects again. The group leaves the dock with the last session.
- The group is made in a window that starts from the saved servers. Changes there do not touch the saved servers.
- To change a file, the Servers tab shows its computers in the place of the saved servers, and writes each change at once, as it does for those. Two windows at the same time were confusing.
- `rusty start:i:0` in a section: the computer does not start with the file. It waits in the dock for a click. When every one waits, the first starts all the same. The question before connecting names them too, and says which ones wait.

## Consequences

- To use one computer of a group in `mstsc`, export it from its card as an `.rdp` file.
- A user who cancels a sign-in goes on to the next computer.
